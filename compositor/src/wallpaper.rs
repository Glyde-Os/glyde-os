//! The wallpaper engine. Pictures are decoded in a thread, scaled once to cover the screen and
//! kept only as a GPU texture. Live wallpapers are drawn from a few dozen plain blocks each
//! frame, and they only move while they can be seen (no app in front, the switcher, settings).

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{element::texture::TextureBuffer, gles::GlesTexture, ImportMem},
    },
    reexports::calloop::{
        channel::{self, Event, Sender},
        timer::{TimeoutAction, Timer},
    },
    utils::{Size, Transform},
};

use crate::{
    cockpit::{Draw, Rect, Rgba},
    config::Wall,
    Desk,
};

/// The live wallpapers, by config name and the name shown in settings.
pub const LIVE: &[(&str, &str)] = &[("drive", "Living Road"), ("horizon", "Moonlit lake"), ("road", "Night road"), ("calm", "Calm lake")];

/// Thumbnail makers: one, since a big photo takes a lot of memory while it is read (a 4 GB PC with
/// two at once reached 274 MB); each is kept in ~/.cache/glyde/thumbs, so only the first look waits.
const WORKERS: usize = 1;

#[derive(Default)]
struct Todo {
    thumbs: VecDeque<(PathBuf, (i32, i32))>,
    workers: usize,
}

type Decoded = (Vec<u8>, (i32, i32), PathBuf);

pub struct Wallpaper {
    pub texture: Option<TextureBuffer<GlesTexture>>,
    /// a decoded picture waiting to be uploaded: (pixels RGBA, size, for which path)
    pending: Option<Decoded>,
    /// the next picture, read before the change begins
    ahead: Option<Decoded>,
    /// thumbnails for the settings page, waiting to be uploaded
    thumbs: Vec<Decoded>,
    tx: Sender<(bool, Decoded)>,
    /// thumbnails still to make, and their size; two workers take from it
    todo: Arc<Mutex<Todo>>,
}

pub fn init(event_loop: &smithay::reexports::calloop::LoopHandle<'static, Desk>) -> Wallpaper {
    let (tx, rx) = channel::channel();
    event_loop
        .insert_source(rx, |event, _, state: &mut Desk| {
            if let Event::Msg((thumb, pic)) = event {
                if thumb {
                    if state.settings.is_some() {
                        state.wallpaper.thumbs.push(pic);
                        state.needs_redraw = true;
                    }
                } else if state.config.wall() == Wall::Image(pic.2.clone()) {
                    state.wallpaper.pending = Some(pic);
                    state.needs_redraw = true;
                } else if state.wall_change.as_ref().is_some_and(|c| c.to == Wall::Image(pic.2.clone())) {
                    state.wallpaper.ahead = Some(pic);
                    state.needs_redraw = true;
                }
            }
        })
        .expect("wallpaper channel");
    Wallpaper { texture: None, pending: None, ahead: None, thumbs: Vec::new(), tx, todo: Default::default() }
}

/// Memory used for reading pictures goes back to the system.
fn give_back() {
    unsafe { libc::malloc_trim(0) };
}

/// Decode and scale to cover `size` (cropping the overflow), off the event loop.
fn decode(path: &Path, size: (i32, i32)) -> Option<(Vec<u8>, (i32, i32))> {
    // by what is in the file: pictures with the wrong ending are common
    let open = || image::ImageReader::open(path)?.with_guessed_format()?.decode();
    let img = open().map_err(|e: image::ImageError| tracing::warn!("wallpaper {}: {e}", path.display())).ok()?;
    let (w, h) = (size.0.max(1) as u32, size.1.max(1) as u32);
    // much bigger than needed: quickly down to near the size first
    let img = if img.width() > w * 4 && img.height() > h * 4 {
        let k = (w as f32 * 2.0 / img.width() as f32).max(h as f32 * 2.0 / img.height() as f32);
        img.thumbnail_exact((img.width() as f32 * k) as u32, (img.height() as f32 * k) as u32)
    } else {
        img
    };
    let img = img.resize_to_fill(w, h, image::imageops::FilterType::Triangle);
    Some((img.to_rgba8().into_raw(), (w as i32, h as i32)))
}

/// A thumbnail, from the small copy kept in ~/.cache/glyde/thumbs when there is one.
fn thumbnail(path: &Path, size: (i32, i32)) -> Option<(Vec<u8>, (i32, i32))> {
    use std::hash::{Hash, Hasher};
    let time = path.metadata().and_then(|m| m.modified()).ok();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (path, time, size).hash(&mut h);
    let dir = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).unwrap_or_else(|| crate::state::home().join(".cache"));
    let dir = dir.join("glyde/thumbs");
    let kept = dir.join(format!("{:016x}.png", h.finish()));
    if let Ok(img) = image::open(&kept) {
        let img = img.to_rgba8();
        return Some(((img.width() as i32, img.height() as i32), img.into_raw())).map(|(s, px)| (px, s));
    }
    let (px, (w, h)) = decode(path, size)?;
    // written beside, then moved: a half-written one is never read
    let _ = std::fs::create_dir_all(&dir);
    let part = kept.with_extension(format!("{:?}.part", std::thread::current().id()));
    if image::save_buffer_with_format(&part, &px, w as u32, h as u32, image::ColorType::Rgba8, image::ImageFormat::Png).is_ok() {
        let _ = std::fs::rename(&part, &kept);
    }
    Some((px, (w, h)))
}

/// Where the wallpapers that come with Glyde are installed (see CREDITS.md for the photographs).
pub const SHIPPED: &str = "/usr/share/backgrounds/glyde";

/// Pictures to choose from: the usual wallpaper folders, newest first, at most `max`.
/// (Not all of Pictures: logos, icons and family photos lie there too.)
pub fn pictures(max: usize) -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let mut dirs = vec![
        home.join(".local/share/glyde/wallpapers"),
        home.join("Pictures/Wallpapers"),
        home.join("Pictures/wallpapers"),
        home.join(".config/omarchy/current/theme/backgrounds"),
    ];
    // Glyde's own (look/wallpapers in the source), after the account's: the newest come first
    dirs.push(PathBuf::from(SHIPPED));
    dirs.extend(crate::past::NAMES.iter().map(|(_, id)| home.join(".local/share").join(id).join("wallpapers")));
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for d in dirs {
        let shipped = d == Path::new(SHIPPED);
        let Ok(entries) = std::fs::read_dir(&d) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
            if !matches!(ext.as_str(), "jpg" | "jpeg" | "png") {
                continue;
            }
            let p = std::fs::canonicalize(&p).unwrap_or(p);
            if found.iter().any(|(_, q)| *q == p) {
                continue;
            }
            // Glyde's own after the account's pictures, by name (their time says only when installed)
            let t = if shipped { std::time::UNIX_EPOCH } else { e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH) };
            found.push((t, p));
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found.into_iter().take(max).map(|(_, p)| p).collect()
}

/// Super+W: the next wallpaper, through a short dip to black. A picture is read first, while the
/// old one still shows (at most `WAIT`); then dark by `DOWN`, the new one put on, and up in `UP`.
pub struct WallChange {
    asked: std::time::Instant,
    /// when the dip began (none: the new picture is still being read)
    at: Option<std::time::Instant>,
    to: Wall,
    put: bool,
    ready_at: Option<std::time::Instant>,
}
const DOWN: f32 = 0.16;
const UP: f32 = 0.45;
const WAIT: f32 = 2.0;

/// Every wallpaper, in the settings page's order: the live ones, then the pictures.
pub fn all_walls() -> Vec<Wall> {
    LIVE.iter().map(|(n, _)| Wall::Live((*n).into())).chain(pictures(500).into_iter().map(Wall::Image)).collect()
}

/// What a wallpaper is called on screen.
pub fn wall_name(w: &Wall) -> String {
    match w {
        Wall::Live(n) => LIVE.iter().find(|l| l.0 == n).map(|l| l.1.to_string()).unwrap_or_else(|| n.clone()),
        Wall::Image(p) => p.file_stem().map(|s| s.to_string_lossy().replace(['_', '-'], " ")).unwrap_or_default(),
    }
}

impl Wallpaper {
    /// Forget the picture read for a change that won't come.
    pub fn cancel_ahead(&mut self) {
        self.ahead = None;
    }
}

impl Desk {
    /// Super+W (back: with Shift): the desktop comes into view and the next wallpaper comes on.
    pub fn next_wallpaper(&mut self, step: i32) {
        // a period goes round its own: its road and its photos; Today, all the others
        let walls = if crate::era::on() {
            std::iter::once(Wall::Live(LIVE[0].0.into())).chain(crate::era::photos().into_iter().map(Wall::Image)).collect()
        } else {
            all_walls()
        };
        if walls.is_empty() {
            return;
        }
        // from the one coming, if a change is still on its way
        let now = self.wall_change.as_ref().map(|c| c.to.clone()).unwrap_or_else(|| self.config.wall());
        let at = walls.iter().position(|w| *w == now).map(|i| i as i32).unwrap_or(-1);
        let n = walls.len() as i32;
        let i = (at + step).rem_euclid(n) as usize;
        let to = walls[i].clone();
        self.say(&format!("Wallpaper: {}  ({} of {})", wall_name(&to), i + 1, n));
        self.fade_to_wall(to);
    }

    /// The desktop comes into view and this wallpaper fades in (Super+W, `glyde msg wallpaper`).
    pub fn fade_to_wall(&mut self, to: Wall) {
        if !self.gears.is_empty() && !self.home {
            self.toggle_home();
        }
        self.launcher = None;
        self.settings = None;
        // already dark: just a different one comes up
        let started = match &self.wall_change {
            Some(c) if !c.put || c.ready_at.is_none_or(|r| r.elapsed().as_secs_f32() < UP * 0.5) => c.at,
            _ => None,
        };
        self.wallpaper.ahead = None;
        if let Wall::Image(p) = &to {
            self.read_ahead(p.clone());
        }
        self.wall_change = Some(WallChange { asked: std::time::Instant::now(), at: started, to, put: false, ready_at: None });
        self.needs_redraw = true;
    }

    /// Read the picture that comes next. One at a time, and only the last one asked for:
    /// holding Super+W down doesn't read them all.
    fn read_ahead(&self, p: PathBuf) {
        use std::sync::atomic::{AtomicU32, Ordering};
        static TURN: AtomicU32 = AtomicU32::new(0);
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let turn = TURN.fetch_add(1, Ordering::Relaxed) + 1;
        let (size, tx) = ((self.pixels.w, self.pixels.h), self.wallpaper.tx.clone());
        std::thread::spawn(move || {
            let _one = ONE.lock();
            if TURN.load(Ordering::Relaxed) == turn {
                if let Some((px, sz)) = decode(&p, size) {
                    let _ = tx.send((false, (px, sz, p)));
                }
                give_back();
            }
        });
    }

    /// While a change is under way: how dark it is now (0..1), and the new wallpaper put on at the bottom.
    pub fn wall_change_dark(&mut self) -> f32 {
        let Some(c) = self.wall_change.as_mut() else { return 0.0 };
        self.needs_redraw = true;
        if c.at.is_none() {
            let ready = !matches!(c.to, Wall::Image(_)) || self.wallpaper.ahead.is_some() || c.asked.elapsed().as_secs_f32() > WAIT;
            if !ready {
                return 0.0;
            }
            c.at = Some(std::time::Instant::now());
        }
        let t = c.at.map_or(0.0, |a| a.elapsed().as_secs_f32());
        if t < DOWN {
            let k = t / DOWN;
            return k * k * (3.0 - 2.0 * k);
        }
        if !c.put {
            c.put = true;
            let to = c.to.clone();
            self.choose_wall(to);
            self.config.save();
            if matches!(self.config.wall(), Wall::Image(_)) {
                // (when it is still being read, it comes by itself)
                self.wallpaper.texture = None;
                self.wallpaper.pending = self.wallpaper.ahead.take();
            } else {
                self.load_wallpaper();
            }
            return 1.0;
        }
        let c = self.wall_change.as_mut().unwrap();
        if c.ready_at.is_none() {
            let ready = !matches!(self.config.wall(), Wall::Image(_)) || self.wallpaper.texture.is_some() || c.asked.elapsed().as_secs_f32() > DOWN + 2.0 * WAIT;
            if !ready {
                return 1.0;
            }
            c.ready_at = Some(std::time::Instant::now());
        }
        let up = c.ready_at.unwrap().elapsed().as_secs_f32() / UP;
        if up >= 1.0 {
            self.wall_change = None;
            return 0.0;
        }
        let k = 1.0 - up;
        k * k * (3.0 - 2.0 * k)
    }

    /// A wallpaper chosen (Settings, Super+W): in a period, its road or one of its photos stays the
    /// period's own; in Today, it is the wallpaper of your own.
    pub fn choose_wall(&mut self, w: Wall) {
        self.config.theme_road = w == Wall::Live("drive".into());
        let photo = match &w {
            Wall::Image(p) if crate::era::on() && crate::era::photos().contains(p) => Some(p.clone()),
            _ => None,
        };
        self.config.theme_photo = photo.is_some();
        match (photo, crate::era::year()) {
            (Some(p), Some(y)) => {
                self.config.photo.insert(y.into(), p);
            }
            _ if !crate::era::on() => self.config.wallpaper = w,
            _ => {}
        }
    }

    /// Start showing the configured wallpaper (a picture loads in the background).
    pub fn load_wallpaper(&mut self) {
        // a picture going to a picture (a theme change): the old one stays until the new one is
        // read, so the calm lake never shows for a moment in between
        if !matches!(self.config.wall(), Wall::Image(_)) {
            self.wallpaper.texture = None;
        }
        self.wallpaper.pending = None;
        if !matches!(self.config.wall(), Wall::Image(_)) || !crate::era::on() {
            crate::era::set_tint(None);
        }
        // a picture that is gone (a period photo an update took away, a file moved): the road,
        // for now; the setting stays, should the file come back
        if let Wall::Image(p) = self.config.wall() {
            if !p.is_file() {
                tracing::info!("wallpaper {}: not there, the road instead", p.display());
                if self.config.wallpaper == Wall::Image(p) {
                    self.config.wallpaper = Wall::Live("drive".into());
                }
            }
        }
        if let Wall::Image(p) = &self.config.wall() {
            let (p, size, tx) = (p.clone(), (self.pixels.w, self.pixels.h), self.wallpaper.tx.clone());
            std::thread::spawn(move || {
                if let Some((px, sz)) = decode(&p, size) {
                    let _ = tx.send((false, (px, sz, p)));
                }
                give_back();
            });
        }
        self.needs_redraw = true;
    }

    /// Thumbnails, made by at most two quiet threads: big pictures need a lot of memory while
    /// they are read. A newer request replaces what is still waiting.
    pub fn request_thumbs(&mut self, paths: Vec<PathBuf>, size: (i32, i32)) {
        let todo = self.wallpaper.todo.clone();
        let Ok(mut t) = todo.lock() else { return };
        t.thumbs = paths.into_iter().map(|p| (p, size)).collect();
        while t.workers < WORKERS.min(t.thumbs.len()) {
            t.workers += 1;
            let (tx, todo) = (self.wallpaper.tx.clone(), todo.clone());
            std::thread::spawn(move || {
                // the desktop itself goes first
                unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 10) };
                loop {
                    let Ok(mut t) = todo.lock() else { break };
                    let Some((p, size)) = t.thumbs.pop_front() else {
                        // leaving is settled under the lock: no request is missed
                        t.workers -= 1;
                        break;
                    };
                    drop(t);
                    if let Ok(Some((px, sz))) = std::panic::catch_unwind(|| thumbnail(&p, size)) {
                        let _ = tx.send((true, (px, sz, p)));
                    }
                }
                give_back();
            });
        }
    }

    /// Upload decoded pictures (needs the renderer, so it happens while drawing).
    pub fn upload_wallpaper(&mut self) {
        let thumbs = std::mem::take(&mut self.wallpaper.thumbs);
        if let (Some(backend), Some(settings)) = (self.backend.as_mut(), self.settings.as_mut()) {
            let renderer = backend.renderer();
            for (px, (w, h), path) in thumbs {
                if let Ok(tex) = renderer.import_memory(&px, Fourcc::Abgr8888, Size::from((w, h)), false) {
                    settings.thumbs.insert(path, TextureBuffer::from_texture(renderer, tex, 1, Transform::Normal, None));
                }
            }
        }
        let Some((px, (w, h), path)) = self.wallpaper.pending.take() else { return };
        // a period's own photo lends the bar its colours; any other picture, none
        let own = crate::era::on() && crate::era::photos().contains(&path);
        crate::era::set_tint(own.then(|| crate::era::tint_of(&px)));
        let Some(backend) = self.backend.as_mut() else { return };
        let renderer = backend.renderer();
        match renderer.import_memory(&px, Fourcc::Abgr8888, Size::from((w, h)), false) {
            Ok(tex) => {
                self.wallpaper.texture = Some(TextureBuffer::from_texture(renderer, tex, 1, Transform::Normal, None));
            }
            Err(e) => tracing::warn!("wallpaper upload: {e:?}"),
        }
    }

    /// The live wallpaper moves only while it can be seen.
    pub fn wallpaper_moving(&self) -> bool {
        // (the dashboard's needles move over a still picture too)
        let dash = self.drive.cabin.is_some() && (self.config.dashboard || self.chrome.cabin_sunk(false) < 1.0);
        !self.lock.on
            && (matches!(&self.config.wall(), Wall::Live(n) if n != "calm") || dash)
            && (self.gears.is_empty() || self.home || self.switcher.is_some() || self.settings.is_some())
    }

    /// How far apart its pictures are: 30 a second (the road moves slowly, and that halves the
    /// work), every frame only while something quick happens (the start, a car overtaking).
    fn wall_every(&self) -> Duration {
        let quick = self.ignition.running() || self.drive.scene.pass >= 0.0 || self.journey.is_some();
        let every = if quick { Duration::ZERO } else { Duration::from_millis(33) };
        // a slow machine: never more than a third of its time for the picture
        every.max(self.perf.wall_pause())
    }

    /// Time for its next picture? When it isn't yet, a timer will say so.
    pub fn wallpaper_due(&mut self) -> bool {
        if !self.wallpaper_moving() {
            return false;
        }
        let (every, since) = (self.wall_every(), self.wall_at.elapsed());
        if since + Duration::from_millis(3) >= every {
            return true;
        }
        if !self.wall_timer {
            self.wall_timer = true;
            let _ = self.loop_handle.insert_source(Timer::from_duration(every - since), |_, _, state| {
                state.wall_timer = false;
                state.needs_redraw = true;
                TimeoutAction::Drop
            });
        }
        false
    }
}

// ---- live wallpapers

fn lerp(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, 1.0]
}

/// Cheap repeatable "random" in 0..1.
fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new((x.round() as i32, y.round() as i32).into(), ((w.round() as i32).max(1), (h.round() as i32).max(1)).into())
}

/// A sky from `top` to `bottom` colour in bands, over `r` from y0 to y1.
fn bands(out: &mut Vec<(Draw, f32)>, r: Rect, y0: f32, y1: f32, top: Rgba, bottom: Rgba, n: i32) {
    let step = (y1 - y0) / n as f32;
    for i in 0..n {
        let y = y0 + i as f32 * step;
        let c = lerp(top, bottom, i as f32 / (n - 1).max(1) as f32);
        out.push((Draw::Solid(rect(r.loc.x as f32, y, r.size.w as f32, step + 1.0), c), 1.0));
    }
}

/// Draw a live wallpaper into `r`, front to back. `accent` is the light colour.
pub fn live(name: &str, r: Rect, t: f32, accent: Rgba) -> Vec<(Draw, f32)> {
    // all drawn by the Living Road's shader: the road (with the dash, or without), the lake
    match name {
        "drive" if crate::era::on() => return vec![(Draw::Era(r), 1.0)],
        "drive" | "road" => return vec![(Draw::Road(r, 0), 1.0)],
        "horizon" => return vec![(Draw::Road(r, 1), 1.0)],
        "calm" => return vec![(Draw::Road(r, 2), 1.0)],
        _ => {}
    }
    let mut out = Vec::with_capacity(160);
    let (x0, y0, w, h) = (r.loc.x as f32, r.loc.y as f32, r.size.w as f32, r.size.h as f32);
    let unit = (w / 1920.0).max(0.12);
    let night_top: Rgba = [0.012, 0.012, 0.022, 1.0];
    let haze: Rgba = lerp([0.03, 0.02, 0.03, 1.0], accent, 0.07);
    let ground: Rgba = [0.008, 0.008, 0.011, 1.0];
    match name {
        "road" => {
            let hz = y0 + h * 0.46;
            // markings coming towards you: the centre dashes and the edge posts
            let speed = 0.35;
            for k in 0..12 {
                let z = ((k as f32 + t * speed * 12.0 / 4.0) % 12.0) / 12.0; // 0 far .. 1 near
                let p = z * z;
                let y = hz + (y0 + h - hz) * p;
                let half_road = w * (0.02 + 0.55 * p);
                let a = 0.15 + 0.85 * z;
                let dash_h = (2.0 + 26.0 * p) * unit.max(0.3);
                let dash_w = (1.5 + 10.0 * p) * unit.max(0.3);
                out.push((Draw::Solid(rect(x0 + w / 2.0 - dash_w / 2.0, y, dash_w, dash_h), [0.55, 0.5, 0.45, 1.0]), a * 0.5));
                for side in [-1.0, 1.0] {
                    let px = x0 + w / 2.0 + side * half_road;
                    out.push((Draw::Solid(rect(px - dash_w / 2.0, y - dash_h, dash_w, dash_h), accent), a * 0.8));
                }
            }
            // the road's edges, as fine steps
            let steps = 64;
            for s in 0..steps {
                let p = (s as f32 / steps as f32).powi(2);
                let y = hz + (y0 + h - hz) * p;
                let half_road = w * (0.02 + 0.55 * p);
                let hh = (y0 + h - hz) / steps as f32 * 2.2;
                for side in [-1.0, 1.0] {
                    let px = x0 + w / 2.0 + side * half_road;
                    out.push((Draw::Solid(rect(px - 1.0, y, 2.0 * unit.max(0.5), hh), accent), 0.10 + 0.25 * p));
                }
            }
            // horizon glow and line
            out.push((Draw::Solid(rect(x0, hz, w, 1.0), lerp(haze, accent, 0.35)), 1.0));
            for i in 0..10 {
                let a = 0.10 * (1.0 - i as f32 / 10.0);
                out.push((Draw::Solid(rect(x0, hz - (i + 1) as f32 * 3.0 * unit.max(0.4), w, 3.0 * unit.max(0.4)), accent), a));
            }
            bands(&mut out, r, hz, y0 + h, haze, ground, 14);
            bands(&mut out, r, y0, hz, night_top, haze, 18);
        }
        "calm" => {
            bands(&mut out, r, y0 + h * 0.6, y0 + h, haze, ground, 10);
            bands(&mut out, r, y0, y0 + h * 0.6, night_top, haze, 16);
        }
        _ => {
            // horizon: a slow light travels along the line where the sky meets the ground
            let hz = y0 + h * 0.62;
            let period = 9.0;
            let ph = (t / period) * std::f32::consts::TAU;
            let cx = x0 + w * (0.5 + 0.40 * ph.sin());
            let segs = 28;
            let span = w * 0.22;
            for s in 0..segs {
                let off = (s as f32 / (segs - 1) as f32) * 2.0 - 1.0;
                let glow = (1.0 - off.abs()).powf(1.6);
                let sw = span / segs as f32 + 1.0;
                out.push((Draw::Solid(rect(cx + off * span / 2.0, hz - 1.0, sw, 3.0 * unit.max(0.5)), accent), glow));
                // a soft bloom above and below the light
                out.push((Draw::Solid(rect(cx + off * span / 2.0, hz - 14.0 * unit, sw, 28.0 * unit), accent), glow * 0.07));
            }
            out.push((Draw::Solid(rect(x0, hz, w, 1.0), lerp(haze, accent, 0.25)), 1.0));
            // stars, gently twinkling
            for i in 0..70u32 {
                let sx = x0 + hash(i) * w;
                let sy = y0 + hash(i + 1000) * (hz - y0) * 0.92;
                let size = if hash(i + 2000) > 0.85 { 2.0 } else { 1.0 } * unit.max(0.6);
                let tw = 0.35 + 0.35 * ((t * (0.3 + hash(i + 3000)) + hash(i + 4000) * 6.0).sin() + 1.0) / 2.0;
                out.push((Draw::Solid(rect(sx, sy, size, size), [0.8, 0.8, 0.85, 1.0]), tw * (1.0 - (sy - y0) / (hz - y0)).max(0.15)));
            }
            bands(&mut out, r, hz, y0 + h, lerp(haze, ground, 0.4), ground, 10);
            bands(&mut out, r, y0, hz, night_top, haze, 20);
        }
    }
    out
}
