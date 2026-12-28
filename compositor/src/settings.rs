//! The settings page: it takes the windshield like an app would, drawn in the cockpit's own
//! style. Sections on the left, their controls on the right. Mouse or keyboard (arrows, Enter,
//! Esc). Changes apply at once and are saved to the config file.

use std::{collections::HashMap, path::PathBuf, time::Instant};

use smithay::backend::renderer::{element::texture::TextureBuffer, gles::GlesTexture};

use crate::{
    cockpit::{self as c, Align, Draw, Frame, Rect},
    config::Wall,
    text::Face,
    wallpaper, Desk,
};

pub const SECTIONS: &[&str] = &["Theme", "Wallpaper", "Look", "Sound", "Network", "AXEL", "Display", "Keys", "Update", "About"];
pub const THEME: usize = 0;
pub const WALLPAPER: usize = 1;
pub const LOOK: usize = 2;
pub const SOUND: usize = 3;
pub const NETWORK: usize = 4;
pub const AXEL: usize = 5;
pub const DISPLAY: usize = 6;
pub const KEYS: usize = 7;
pub const UPDATE: usize = 8;
pub const ABOUT: usize = 9;
const NAV_W: i32 = 240;
const PAD: i32 = 44;
const TILE_W: i32 = 224;
const TILE_GAP: i32 = 18;
const SEGS: i32 = 24;
const MAX_PICTURES: usize = 2000;
/// Thumbnails kept while scrolling.
const KEEP_THUMBS: usize = 90;

const SHORTCUTS: &[(&str, &str)] = &[
    ("Space", "Drive line: apps, files, math, messages"),
    ("Enter", "New terminal"),
    ("Q", "Close the app"),
    ("1 \u{2026} 9", "Go to that app"),
    ("hold + Right", "All apps as cards, let go to pick"),
    ("P", "Passenger seat: two apps side by side"),
    ("Shift + Left, Right", "Move the line between two apps (or drag it)"),
    ("O", "Keyboard to the other seat"),
    (",", "Settings"),
    ("A", "Talk to AXEL: he listens until you stop, and answers aloud"),
    ("C", "Claude Code: the latest conversation"),
    ("Shift + C", "Claude Code: all conversations"),
    ("N", "Wi-Fi"),
    ("Shift + N", "Bluetooth"),
    ("F", "The whole screen for this app, and back"),
    ("H", "The open road and the instruments: apps step aside"),
    ("I", "The dashboard stays on the wallpaper, or goes"),
    ("W", "Next wallpaper (Shift: the one before)"),
    ("M", "Messages: all of them, and do not disturb"),
    ("L", "Lock the screen"),
    ("K", "These shortcuts"),
    ("Esc", "Power: lock, sleep, log out, restart, shut down"),
    ("=Print", "Screenshot, into Pictures/Screenshots"),
    ("Shift + S", "Screenshot too, for keyboards without Print"),
    ("Shift + E", "Log out (the power button has the rest)"),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    Section(usize),
    /// a period theme, or today (era.rs)
    Theme(&'static str),
    Wall(Wall),
    Accent(&'static str),
    Volume,
    Mute,
    Brightness,
    Mod(&'static str),
    /// lock the screen after this many quiet minutes (0: never)
    LockAfter(u32),
    Screens(&'static str),
    /// how large everything is drawn (scale.rs CHOICES)
    Scale(&'static str),
    /// AXEL answers aloud: asked, always, off
    AxelVoice(&'static str),
    Ignition,
    Music,
    Dashboard,
    /// the dash along the top (true) or the bottom
    DashPlace(bool),
    /// the dash see-through
    DashClear,
    Dress,
    /// look for updates now, install them, look once a day
    Look,
    Update,
    Daily,
    /// Wi-Fi or Bluetooth on and off, and its list in the drive line
    Radio(crate::radio::Radio),
    RadioList(crate::radio::Radio),
    /// AXEL's brain: claude, gemini, codex, local, off
    Brain(&'static str),
    /// a problem with Glyde: a form on GitHub, filled in (report.rs)
    Report,
    Close,
}

const LOCK_CHOICES: [u32; 5] = [5, 10, 15, 30, 0];

pub struct Settings {
    pub section: usize,
    /// keyboard focus: an index into `controls()`
    pub focus: usize,
    pub opened: Instant,
    pub pictures: Vec<PathBuf>,
    pub thumbs: HashMap<PathBuf, TextureBuffer<GlesTexture>>,
    pub brightness: Option<f32>,
    /// the wallpapers' first row shown, and the wheel's part of a row
    scroll: i32,
    wheel: f64,
    /// Network: how the computer is connected (None until read)
    pub net: Option<crate::radio::Status>,
}

fn brightness() -> Option<f32> {
    std::fs::read_dir("/sys/class/backlight").ok()?.flatten().find_map(|e| {
        let num = |f: &str| std::fs::read_to_string(e.path().join(f)).ok()?.trim().parse::<f32>().ok();
        Some(num("brightness")? / num("max_brightness").filter(|m| *m > 0.0)?)
    })
}

fn own_memory_mb() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/smaps_rollup").ok()?;
    let kb: u64 = s.lines().find(|l| l.starts_with("Private_Dirty:"))?.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024)
}

/// What the settings page needs to know to lay itself out and draw.
pub struct Ctx<'a> {
    pub page: Rect,
    pub wall: Wall,
    pub accent: &'a str,
    pub mod_key: &'a str,
    pub vol: Option<(f32, bool)>,
    /// the key the shortcuts use right now
    pub mod_super: bool,
    pub lock_after: u32,
    pub ignition: bool,
    pub music: bool,
    pub dashboard: bool,
    pub dash_top: bool,
    pub dash_clear: bool,
    pub weather: &'a str,
    pub binds: &'a [(char, String)],
    pub dress: bool,
    pub screens: &'a str,
    pub scale: &'a str,
    /// the scale "auto" gives on this screen
    pub auto_scale: f64,
    pub axel_voice: &'a str,
    pub daily: bool,
    pub updates: &'a crate::update::Updates,
    pub brain: &'a str,
    /// AXEL can speak (Kokoro) and listen
    pub voice_ready: bool,
}

impl Settings {
    pub fn open(section: usize) -> Self {
        Self {
            section,
            focus: section,
            opened: Instant::now(),
            pictures: wallpaper::pictures(MAX_PICTURES),
            thumbs: HashMap::new(),
            brightness: brightness(),
            scroll: 0,
            wheel: 0.0,
            net: None,
        }
    }

    fn content(page: Rect) -> Rect {
        Rect::new(
            (page.loc.x + NAV_W + PAD, page.loc.y + 34).into(),
            (page.size.w - NAV_W - 2 * PAD, page.size.h - 34 - PAD / 2).into(),
        )
    }

    pub fn tile_size(page: Rect) -> (i32, i32) {
        (TILE_W, TILE_W * page.size.h / page.size.w.max(1))
    }

    fn walls(&self) -> impl Iterator<Item = Wall> + '_ {
        // a period has its own: its road and its photos; Today has all the others
        let era = crate::era::on();
        let period = era.then(crate::era::photos).unwrap_or_default();
        let others = (!era).then(|| wallpaper::LIVE.iter().skip(1).map(|(n, _)| Wall::Live((*n).into())).chain(self.pictures.iter().cloned().map(Wall::Image)));
        std::iter::once(Wall::Live(wallpaper::LIVE[0].0.into())).chain(period.into_iter().map(Wall::Image)).chain(others.into_iter().flatten())
    }

    /// The wallpapers' columns, and rows that fit.
    fn grid(page: Rect) -> (i32, i32) {
        let ct = Self::content(page);
        let (_, th) = Self::tile_size(page);
        let cols = ((ct.size.w + TILE_GAP) / (TILE_W + TILE_GAP)).max(1);
        (cols, ((ct.size.h - 84 + TILE_GAP) / (th + 30 + TILE_GAP)).max(1))
    }

    fn max_scroll(&self, page: Rect) -> i32 {
        let (cols, fit) = Self::grid(page);
        let n = (wallpaper::LIVE.len() + self.pictures.len()) as i32;
        ((n + cols - 1) / cols - fit).max(0)
    }

    /// Scroll so that wallpaper `i` is seen.
    fn reveal(&mut self, page: Rect, i: i32) {
        let (cols, fit) = Self::grid(page);
        let row = i / cols;
        self.scroll = self.scroll.clamp(row - fit + 1, row).clamp(0, self.max_scroll(page));
    }

    /// Every control on the page with its place, in keyboard order.
    pub fn controls(&self, cx: &Ctx) -> Vec<(Control, Rect)> {
        let page = cx.page;
        let mut out: Vec<(Control, Rect)> = (0..SECTIONS.len())
            .map(|i| {
                (Control::Section(i), Rect::new((page.loc.x + 14, page.loc.y + 76 + i as i32 * 40).into(), (NAV_W - 28, 36).into()))
            })
            .collect();
        out.push((Control::Close, Rect::new((page.loc.x + page.size.w - 84 - if crate::era::now() == 1 { 34 } else { 0 }, page.loc.y + if crate::era::now() == 1 { 30 } else { 20 }).into(), (64, 26).into())));
        let ct = Self::content(page);
        let y0 = ct.loc.y + 84;
        match self.section {
            THEME => {
                // two across, as large as fits
                let w = ((ct.size.w - 28) / 2).min((ct.size.h - 84 - 2 * 62) / 2 * 16 / 9).clamp(160, 520);
                let h = w * 9 / 16;
                for (i, e) in crate::era::ERAS.iter().enumerate() {
                    let (x, y) = (i as i32 % 2, i as i32 / 2);
                    out.push((Control::Theme(e.0), Rect::new((ct.loc.x + 4 + x * (w + 28), y0 + y * (h + 62)).into(), (w, h).into())));
                }
            }
            WALLPAPER => {
                let (tw, th) = Self::tile_size(page);
                let (cols, rows_fit) = Self::grid(page);
                let walls = self.walls().skip((self.scroll * cols) as usize).take((cols * rows_fit) as usize);
                for (i, w) in walls.enumerate() {
                    let (r, col) = (i as i32 / cols, i as i32 % cols);
                    let at = (ct.loc.x + col * (TILE_W + TILE_GAP), y0 + r * (th + 30 + TILE_GAP));
                    out.push((Control::Wall(w), Rect::new(at.into(), (tw, th).into())));
                }
            }
            LOOK => {
                // in one row, as close as the page needs
                let step = (ct.size.w / c::ACCENTS.len() as i32).clamp(44, 66);
                let size = (step - 22).clamp(26, 40);
                for (i, (name, _, _)) in c::ACCENTS.iter().enumerate() {
                    out.push((Control::Accent(name), Rect::new((ct.loc.x + i as i32 * step, y0 + 34).into(), (size, size).into())));
                }
                out.push((Control::Ignition, Rect::new((ct.loc.x, y0 + 170).into(), (120, 34).into())));
                out.push((Control::Music, Rect::new((ct.loc.x, y0 + 260).into(), (120, 34).into())));
                out.push((Control::Dashboard, Rect::new((ct.loc.x, y0 + 350).into(), (120, 34).into())));
                out.push((Control::Dress, Rect::new((ct.loc.x, y0 + 440).into(), (120, 34).into())));
                // the bar, in the right-hand column
                let rx = ct.loc.x + (ct.size.w / 2).max(460);
                out.push((Control::DashPlace(false), Rect::new((rx, y0 + 170).into(), (110, 34).into())));
                out.push((Control::DashPlace(true), Rect::new((rx + 120, y0 + 170).into(), (110, 34).into())));
                if !crate::era::on() {
                    out.push((Control::DashClear, Rect::new((rx, y0 + 260).into(), (120, 34).into())));
                }
            }
            SOUND => {
                out.push((Control::Volume, Rect::new((ct.loc.x, y0 + 30).into(), (SEGS * 18 - 4, 22).into())));
                out.push((Control::Mute, Rect::new((ct.loc.x, y0 + 100).into(), (120, 32).into())));
                for (i, s) in ["asked", "always", "off"].into_iter().enumerate() {
                    out.push((Control::AxelVoice(s), Rect::new((ct.loc.x + i as i32 * 176, y0 + 200).into(), (164, 34).into())));
                }
            }
            NETWORK => {
                let st = self.net.clone().unwrap_or_default();
                if st.wifi_there {
                    out.push((Control::Radio(crate::radio::Radio::Wifi), Rect::new((ct.loc.x, y0 + 30).into(), (120, 34).into())));
                    if st.wifi_on {
                        out.push((Control::RadioList(crate::radio::Radio::Wifi), Rect::new((ct.loc.x + 136, y0 + 30).into(), (190, 34).into())));
                    }
                }
                if st.bt_there {
                    out.push((Control::Radio(crate::radio::Radio::Bluetooth), Rect::new((ct.loc.x, y0 + 170).into(), (120, 34).into())));
                    if st.bt_on {
                        out.push((Control::RadioList(crate::radio::Radio::Bluetooth), Rect::new((ct.loc.x + 136, y0 + 170).into(), (190, 34).into())));
                    }
                }
            }
            AXEL => {
                let ids = crate::axel::Brain::ALL.map(|b| b.id());
                let w = ct.size.w.min(720);
                for (i, id) in ids.into_iter().chain(["off"]).enumerate() {
                    out.push((Control::Brain(id), Rect::new((ct.loc.x, y0 + 4 + i as i32 * 84).into(), (w, 70).into())));
                }
                // his voice, apart from which AI he thinks with
                let i = ids.len() as i32 + 1;
                out.push((Control::Brain("voice"), Rect::new((ct.loc.x, y0 + 24 + i * 84).into(), (w, 70).into())));
            }
            DISPLAY => {
                if self.brightness.is_some() {
                    out.push((Control::Brightness, Rect::new((ct.loc.x, y0 + 30).into(), (SEGS * 18 - 4, 22).into())));
                }
                for (i, m) in LOCK_CHOICES.into_iter().enumerate() {
                    out.push((Control::LockAfter(m), Rect::new((ct.loc.x + i as i32 * 96, y0 + 130).into(), (84, 34).into())));
                }
                for (i, s) in ["mirror", "other", "this"].into_iter().enumerate() {
                    out.push((Control::Screens(s), Rect::new((ct.loc.x + i as i32 * 156, y0 + 250).into(), (144, 34).into())));
                }
                for (i, s) in crate::scale::CHOICES.into_iter().enumerate() {
                    out.push((Control::Scale(s), Rect::new((ct.loc.x + i as i32 * 112, y0 + 350).into(), (100, 34).into())));
                }
            }
            KEYS => {
                for (i, m) in ["auto", "alt", "super"].into_iter().enumerate() {
                    out.push((Control::Mod(m), Rect::new((ct.loc.x + i as i32 * 128, y0 + 30).into(), (116, 34).into())));
                }
            }
            UPDATE => {
                out.push((Control::Look, Rect::new((ct.loc.x, y0 + 60).into(), (130, 36).into())));
                if cx.updates.list.as_ref().is_some_and(|l| !l.is_empty()) {
                    out.push((Control::Update, Rect::new((ct.loc.x + 146, y0 + 60).into(), (130, 36).into())));
                }
                out.push((Control::Daily, Rect::new((ct.loc.x, y0 + 140).into(), (120, 34).into())));
            }
            ABOUT => out.push((Control::Report, Rect::new((ct.loc.x, y0 + 270).into(), (180, 36).into()))),
            _ => {}
        }
        out
    }

    pub fn paint(&self, f: &mut Frame, cx: &Ctx, t: f32) {
        let page = cx.page;
        let text = f.text;
        let controls = self.controls(cx);
        let focused = controls.get(self.focus).map(|(k, _)| k.clone());
        let ct = Self::content(page);
        let y0 = ct.loc.y + 84;

        // header of the section
        let (title, about) = match self.section {
            THEME => ("Theme", "A drive through the years. The bar, the road, the letters, the apps and the lock screen change together."),
            WALLPAPER if crate::era::on() => ("Wallpaper", "This period's own: its road, or one of its photos. All the others are in Today's look."),
            WALLPAPER => ("Wallpaper", "Pictures from Pictures/Wallpapers, or a live one. Scroll for more."),
            LOOK if crate::era::on() => ("Look", "This theme brings its own colours. The accent below is for Today's look (Settings > Theme)."),
            LOOK => ("Look", "The accent colour lights the dash, the scanner light and the selection."),
            SOUND => ("Sound", "The wheel over VOL on the dash, and the volume keys, do the same."),
            NETWORK => ("Network", "Wi-Fi and Bluetooth; Super + N and Super + Shift + N open their lists too."),
            AXEL => ("AXEL", "What AXEL thinks with: your own subscription, or an AI on this computer. You can change it any time."),
            DISPLAY => ("Display", "Brightness, how large everything is, when the screen locks itself, and other screens."),
            KEYS => ("Keys", "Every shortcut is the shortcut key plus one more."),
            UPDATE => ("Update", "Your system's packages. Nothing is installed until you say so."),
            _ => ("About", "Glyde Desktop: the cockpit of Glyde OS."),
        };
        f.label(title, ct.loc.x, ct.loc.y + 22, 22.0, c::t_text(), Face::Ui, Align::Left);
        f.label(about, ct.loc.x, ct.loc.y + 54, 12.0, c::t_dim(), Face::Ui, Align::Left);

        let ring = |f: &mut Frame, r: Rect, rad: i32, on: bool, focus: bool| {
            if on {
                f.push(Draw::Round(c::inflate(r, 3), rad + 3, c::red()));
                f.push(Draw::Round(c::inflate(r, 5), rad + 5, c::red_dim()));
            } else if focus {
                f.push(Draw::Round(c::inflate(r, 3), rad + 3, c::rule()));
            }
        };
        let segments = |f: &mut Frame, r: Rect, v: f32| {
            let lit = (v * SEGS as f32).round() as i32;
            for i in 0..SEGS {
                let col = if i < lit { c::red() } else { c::led_off() };
                f.push(Draw::Solid(Rect::new((r.loc.x + i * 18, r.loc.y).into(), (14, r.size.h).into()), col));
            }
            f.label(format!("{}%", (v * 100.0).round()), r.loc.x + r.size.w + 20, r.loc.y + r.size.h / 2, 14.0, c::t_text(), Face::Brand, Align::Left);
        };

        for (k, r) in &controls {
            let focus = Some(k) == focused.as_ref();
            match k {
                Control::Section(_) | Control::Close => {}
                Control::Theme(name) => {
                    let Some((i, (_, shown, what))) = crate::era::ERAS.iter().enumerate().find(|(_, e)| e.0 == *name) else { continue };
                    let on = i == crate::era::now();
                    let y = r.loc.y + r.size.h;
                    f.label(*shown, r.loc.x, y + 20, 17.0, if on { c::t_red() } else { c::t_text() }, Face::Brand, Align::Left);
                    let what = c::fit(text, what, 12.0, Face::Ui, r.size.w);
                    f.label(what, r.loc.x, y + 41, 12.0, c::t_dim(), Face::Ui, Align::Left);
                    if i == 0 {
                        // (the only one without a picture: its colours, and its road's lights)
                        f.push(Draw::Caps(*r, 8, c::glass()));
                        f.push(Draw::Art("today/card".into(), *r));
                    } else {
                        f.push(Draw::Caps(*r, 8, c::glass()));
                        f.push(Draw::Art(format!("{name}/card"), *r));
                    }
                    ring(f, *r, 8, on, focus);
                }
                Control::Wall(w) => {
                    let on = *w == cx.wall;
                    let name = match w {
                        Wall::Live(n) => wallpaper::LIVE.iter().find(|l| l.0 == n).map(|l| l.1.to_string()).unwrap_or_default(),
                        Wall::Image(p) => p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
                    };
                    let name = c::fit(text, &name, 12.0, Face::Ui, r.size.w);
                    f.label(name, r.loc.x, r.loc.y + r.size.h + 16, 12.0, if on { c::t_text() } else { c::t_dim() }, Face::Ui, Align::Left);
                    if matches!(w, Wall::Live(_)) {
                        f.label("LIVE", r.loc.x + 10, r.loc.y + 14, 8.0, c::t_red(), Face::Brand, Align::Left);
                    }
                    f.push(Draw::Caps(*r, 8, c::glass()));
                    match w {
                        Wall::Live(n) => {
                            for (d, a) in wallpaper::live(n, *r, t, c::red()) {
                                f.push_a(d, a);
                            }
                        }
                        Wall::Image(p) => {
                            f.push(Draw::Pic(p.clone(), *r));
                            f.push(Draw::Solid(*r, c::glass2()));
                        }
                    }
                    ring(f, *r, 8, on, focus);
                }
                Control::Accent(name) => {
                    let (_, shown, rgb) = c::ACCENTS.iter().find(|a| a.0 == *name).unwrap();
                    let on = cx.accent == *name;
                    f.label(*shown, r.loc.x + r.size.w / 2, r.loc.y + r.size.h + 18, 12.0, if on { c::t_text() } else { c::t_dim() }, Face::Ui, Align::Center);
                    f.push(Draw::Round(*r, r.size.w / 2, [rgb[0], rgb[1], rgb[2], 1.0]));
                    if on {
                        f.push(Draw::Round(c::inflate(*r, 4), r.size.w / 2 + 4, c::glass()));
                        f.push(Draw::Round(c::inflate(*r, 6), r.size.w / 2 + 6, c::t_text_rgba()));
                    } else if focus {
                        f.push(Draw::Round(c::inflate(*r, 4), r.size.w / 2 + 4, c::rule()));
                    }
                }
                Control::Volume | Control::Brightness => {
                    let (label, v) = match k {
                        Control::Volume => ("VOLUME", cx.vol.map(|(v, m)| if m { 0.0 } else { v }).unwrap_or(0.0)),
                        _ => ("BRIGHTNESS", self.brightness.unwrap_or(0.0)),
                    };
                    f.label(label, r.loc.x, r.loc.y - 16, 9.0, if focus { c::t_text() } else { c::t_faint() }, Face::Brand, Align::Left);
                    segments(f, *r, v.min(1.0));
                    if focus {
                        f.label("Left / Right keys", r.loc.x + r.size.w + 80, r.loc.y + r.size.h / 2, 12.0, c::t_faint(), Face::Ui, Align::Left);
                    }
                }
                Control::Mute => {
                    let muted = cx.vol.map(|v| v.1).unwrap_or(false);
                    let s = if muted { "Muted" } else { "Sound on" };
                    f.label(s, r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2, 13.0, if muted { c::t_amber() } else { c::t_text() }, Face::Ui, Align::Center);
                    f.push(Draw::Round(*r, 8, c::glass2()));
                    ring(f, *r, 8, false, focus);
                    f.push(Draw::Round(c::inflate(*r, 1), 9, c::rule()));
                }
                Control::DashPlace(top) => {
                    let on = cx.dash_top == *top;
                    if !*top {
                        f.label("THE BAR: ALONG THE BOTTOM OR THE TOP", r.loc.x, r.loc.y - 16, 9.0, c::t_dim(), Face::Brand, Align::Left);
                    }
                    let s = if *top { "Top" } else { "Bottom" };
                    f.label(s, r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2, 13.0, if on { c::t_text() } else { c::t_dim() }, Face::Ui, Align::Center);
                    f.push(Draw::Round(*r, 8, if on { c::sel_bg() } else { c::glass2() }));
                    ring(f, *r, 8, on, focus);
                }
                Control::AxelVoice(w) => {
                    let on = cx.axel_voice == *w;
                    if *w == "asked" {
                        let what = if crate::voice::can_speak() {
                            "AXEL ANSWERS ALOUD (ASK HIM ALOUD WITH SUPER + A)"
                        } else {
                            "AXEL'S VOICE: NOT INSTALLED YET (TOOLS/VOICE-SETUP.SH)"
                        };
                        f.label(what, r.loc.x, r.loc.y - 16, 9.0, c::t_dim(), Face::Brand, Align::Left);
                    }
                    let s = match *w {
                        "always" => "Always",
                        "off" => "Never",
                        _ => "When asked aloud",
                    };
                    f.label(s, r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2, 13.0, if on { c::t_text() } else { c::t_dim() }, Face::Ui, Align::Center);
                    f.push(Draw::Round(*r, 8, if on { c::sel_bg() } else { c::glass2() }));
                    ring(f, *r, 8, on, focus);
                }
                Control::Screens(w) => {
                    let on = cx.screens == *w;
                    let s = match *w {
                        "other" => "Only the other",
                        "this" => "Only this one",
                        _ => "The same on both",
                    };
                    f.label(s, r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2, 13.0, if on { c::t_text() } else { c::t_dim() }, Face::Ui, Align::Center);
                    f.push(Draw::Round(*r, 8, if on { c::sel_bg() } else { c::glass2() }));
                    ring(f, *r, 8, on, focus);
                }
                Control::Scale(v) => {
                    let on = cx.scale == *v || (crate::scale::parse(cx.scale) == crate::scale::parse(v) && *v != "auto");
                    let s = crate::scale::label(v);
                    f.label(s, r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2, 13.0, if on { c::t_text() } else { c::t_dim() }, Face::Ui, Align::Center);
                    f.push(Draw::Round(*r, 8, if on { c::sel_bg() } else { c::glass2() }));
                    ring(f, *r, 8, on, focus);
                }
                Control::LockAfter(m) => {
                    let on = cx.lock_after == *m;
                    let s = if *m == 0 { "Never".to_string() } else { format!("{m} min") };
                    f.label(s, r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2, 13.0, if on { c::t_text() } else { c::t_dim() }, Face::Ui, Align::Center);
                    f.push(Draw::Round(*r, 8, if on { c::sel_bg() } else { c::glass2() }));
                    ring(f, *r, 8, on, focus);
                }
                Control::Report => {
                    f.label("SOMETHING WRONG?", r.loc.x, r.loc.y - 16, 9.0, c::t_dim(), Face::Brand, Align::Left);
                    f.label("Report a problem", r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2, 13.0, c::t_text(), Face::Ui, Align::Center);
                    f.push(Draw::Round(*r, 8, c::glass2()));
                    ring(f, *r, 8, false, focus);
                    let y = r.loc.y + r.size.h + 20;
                    f.label("Opens a form on GitHub with your Glyde version and PC model filled in. You can read and change it all;", r.loc.x, y, 12.0, c::t_dim(), Face::Ui, Align::Left);
                    f.label("nothing is sent until you press Create there. It is public, and needs a free GitHub account.", r.loc.x, y + 20, 12.0, c::t_dim(), Face::Ui, Align::Left);
                }
                Control::Look | Control::Update => {
                    let on = *k == Control::Update;
                    let s = if on { "Update now" } else if cx.updates.looking { "Looking\u{2026}" } else { "Look now" };
                    f.label(s, r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2, 13.0, c::t_text(), Face::Ui, Align::Center);
                    f.push(Draw::Round(*r, 8, if on { c::sel_bg() } else { c::glass2() }));
                    ring(f, *r, 8, on, focus);
                }
                Control::Ignition | Control::Music | Control::Dashboard | Control::Dress | Control::Daily | Control::DashClear => {
                    let (on, what) = match k {
                        Control::DashClear => (cx.dash_clear, "THE BAR SEE-THROUGH (OR DOUBLE-CLICK THE BAR)"),
                        Control::Ignition => (cx.ignition, "IGNITION: THE CAR STARTS WHEN YOU LOG IN, AND STOPS WHEN YOU LOCK"),
                        Control::Dress => (cx.dress, "FILES, PASSWORD WINDOWS AND MENUS IN GLYDE'S COLOURS (APPS OPENED FROM NOW ON)"),
                        Control::Daily => (cx.daily, "LOOK BY ITSELF ONCE A DAY"),
                        Control::Dashboard => (cx.dashboard, "DASHBOARD STAYS ON THE WALLPAPER, ANY WALLPAPER (SUPER + I; OFF: AT THE START, AND WITH SUPER + H)"),
                        _ => (cx.music, "MUSIC LIGHTS UP THE LIVING ROAD"),
                    };
                    f.label(what, r.loc.x, r.loc.y - 16, 9.0, c::t_dim(), Face::Brand, Align::Left);
                    let s = if on { "On" } else { "Off" };
                    f.label(s, r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2, 13.0, if on { c::t_text() } else { c::t_dim() }, Face::Ui, Align::Center);
                    f.push(Draw::Round(*r, 8, if on { c::sel_bg() } else { c::glass2() }));
                    ring(f, *r, 8, on, focus);
                }
                Control::Radio(radio) => {
                    let st = self.net.clone().unwrap_or_default();
                    let on = if *radio == crate::radio::Radio::Wifi { st.wifi_on } else { st.bt_on };
                    let s = if on { "On" } else { "Off" };
                    f.label(s, r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2, 13.0, if on { c::t_text() } else { c::t_dim() }, Face::Ui, Align::Center);
                    f.push(Draw::Round(*r, 8, if on { c::sel_bg() } else { c::glass2() }));
                    ring(f, *r, 8, on, focus);
                }
                Control::RadioList(radio) => {
                    let s = if *radio == crate::radio::Radio::Wifi { "Choose a network" } else { "Devices" };
                    f.label(s, r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2, 13.0, c::t_text(), Face::Ui, Align::Center);
                    f.push(Draw::Round(*r, 8, c::glass2()));
                    ring(f, *r, 8, false, focus);
                    f.push(Draw::Round(c::inflate(*r, 1), 9, c::rule()));
                }
                Control::Brain(id) => {
                    let on = cx.brain == *id;
                    let (name, about, ready) = match crate::axel::Brain::from_name(id) {
                        Some(b) => (b.name(), b.about(), b.ready()),
                        None if *id == "voice" => ("Voice", "AXEL speaks and listens, all on this PC (about 300 MB, once).", cx.voice_ready),
                        None => ("No AI", "AXEL stays off, and Glyde won't ask again.", true),
                    };
                    let yc = r.loc.y + r.size.h / 2;
                    f.label(name, r.loc.x + 20, yc - 11, 15.0, if on { c::t_text() } else { c::t_dim() }, Face::Ui, Align::Left);
                    f.label(about, r.loc.x + 20, yc + 13, 12.0, c::t_faint(), Face::Ui, Align::Left);
                    let (state, col) = match () {
                        _ if on => ("In use", c::t_red()),
                        _ if *id == "off" => ("", c::t_dim()),
                        _ if *id == "voice" && ready => ("Ready: click to set up again", c::t_dim()),
                        _ if *id == "voice" => ("Set up", c::t_text()),
                        _ if ready => ("Ready: click to use", c::t_dim()),
                        _ if *id == "local" => ("Set up", c::t_text()),
                        _ => ("Set up and log in", c::t_text()),
                    };
                    f.label(state, r.loc.x + r.size.w - 20, yc, 12.0, col, Face::Ui, Align::Right);
                    f.push(Draw::Round(*r, 10, if on { c::sel_bg() } else { c::glass2() }));
                    ring(f, *r, 10, on, focus);
                }
                Control::Mod(m) => {
                    let on = cx.mod_key == *m;
                    let s = match *m {
                        "auto" => "Automatic",
                        "alt" => "Alt",
                        _ => "Super",
                    };
                    f.label(s, r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2, 13.0, if on { c::t_text() } else { c::t_dim() }, Face::Ui, Align::Center);
                    f.push(Draw::Round(*r, 8, if on { c::sel_bg() } else { c::glass2() }));
                    ring(f, *r, 8, on, focus);
                }
            }
        }

        // section extras: words and lists
        match self.section {
            WALLPAPER if self.max_scroll(page) > 0 => {
                let (_, fit) = Self::grid(page);
                let max = self.max_scroll(page);
                let h = ct.loc.y + ct.size.h - y0;
                let knob = (h * fit / (fit + max)).max(24);
                let y = y0 + (h - knob) * self.scroll / max;
                f.push(Draw::Round(Rect::new((page.loc.x + page.size.w - 22, y).into(), (4, knob).into()), 2, c::red()));
                f.push(Draw::Round(Rect::new((page.loc.x + page.size.w - 22, y0).into(), (4, h).into()), 2, c::rule()));
            }
            LOOK => {
                f.label("WEATHER ON THE LIVING ROAD", ct.loc.x, y0 + 514, 9.0, c::t_dim(), Face::Brand, Align::Left);
                let s = match cx.weather {
                    "" => "Off. Type \u{201c}weather\u{201d} and your town in the drive line to switch it on.".to_string(),
                    w => format!("{w} (from open-meteo.com). Type \u{201c}weather off\u{201d} in the drive line to switch it off."),
                };
                f.label(s, ct.loc.x, y0 + 538, 13.0, c::t_text(), Face::Ui, Align::Left);
            }
            SOUND if cx.vol.is_none() => {
                f.label("No sound device found.", ct.loc.x, y0 + 170, 13.0, c::t_dim(), Face::Ui, Align::Left);
            }
            NETWORK => {
                match &self.net {
                    None => f.label("Looking\u{2026}", ct.loc.x, y0 + 8, 13.0, c::t_dim(), Face::Ui, Align::Left),
                    Some(st) => {
                        let wifi = match () {
                            _ if !st.wifi_there => "No Wi-Fi in this computer.".to_string(),
                            _ if !st.wifi_on => "Off.".to_string(),
                            _ => match &st.wifi_net {
                                Some((n, s)) => format!("Connected to {n}, signal {s}%."),
                                None => "On, not connected.".to_string(),
                            },
                        };
                        f.label("WI-FI", ct.loc.x, y0 + 8, 9.0, c::t_faint(), Face::Brand, Align::Left);
                        let at = if st.wifi_there { y0 + 90 } else { y0 + 30 };
                        f.label(wifi, ct.loc.x, at, 13.0, c::t_text(), Face::Ui, Align::Left);
                        let bt = match () {
                            _ if !st.bt_there => "No Bluetooth in this computer.".to_string(),
                            _ if !st.bt_on => "Off.".to_string(),
                            _ if st.bt_connected.is_empty() => "On, nothing connected.".to_string(),
                            _ => format!("Connected: {}.", st.bt_connected.join(", ")),
                        };
                        f.label("BLUETOOTH", ct.loc.x, y0 + 148, 9.0, c::t_faint(), Face::Brand, Align::Left);
                        let at = if st.bt_there { y0 + 230 } else { y0 + 170 };
                        let bt = c::fit(text, &bt, 13.0, Face::Ui, ct.size.w);
                        f.label(bt, ct.loc.x, at, 13.0, c::t_text(), Face::Ui, Align::Left);
                        f.label("CABLE", ct.loc.x, y0 + 290, 9.0, c::t_faint(), Face::Brand, Align::Left);
                        let wired = match &st.wired {
                            Some(n) => format!("Connected ({n})."),
                            None => "No cable connected.".to_string(),
                        };
                        f.label(wired, ct.loc.x, y0 + 314, 13.0, c::t_text(), Face::Ui, Align::Left);
                        f.label("ADDRESS ON THE NETWORK", ct.loc.x, y0 + 370, 9.0, c::t_faint(), Face::Brand, Align::Left);
                        let ip = st.ip.clone().unwrap_or_else(|| "None: not connected.".into());
                        f.label(ip, ct.loc.x, y0 + 394, 13.0, c::t_text(), Face::Ui, Align::Left);
                    }
                }
            }
            DISPLAY => {
                if self.brightness.is_none() {
                    f.label("This screen's brightness can't be changed from here.", ct.loc.x, y0 + 30, 13.0, c::t_dim(), Face::Ui, Align::Left);
                }
                f.label("LOCK THE SCREEN AFTER", ct.loc.x, y0 + 114, 9.0, c::t_faint(), Face::Brand, Align::Left);
                f.label("WITH ANOTHER SCREEN PLUGGED IN", ct.loc.x, y0 + 234, 9.0, c::t_faint(), Face::Brand, Align::Left);
                f.label("SIZE OF EVERYTHING: TEXT, BAR AND APPS", ct.loc.x, y0 + 334, 9.0, c::t_faint(), Face::Brand, Align::Left);
                let auto = crate::scale::label(&cx.auto_scale.to_string());
                f.label(format!("Automatic is {auto} on this screen. Larger suits sharp, dense screens."), ct.loc.x, y0 + 410, 12.0, c::t_dim(), Face::Ui, Align::Left);
                let key = if cx.mod_super { "Super + L" } else { "Alt + L" };
                f.label(format!("{key} locks it now. Not while a video plays."), ct.loc.x, y0 + 190, 12.0, c::t_dim(), Face::Ui, Align::Left);
            }
            KEYS => {
                f.label("SHORTCUT KEY", ct.loc.x, y0 + 14, 9.0, c::t_faint(), Face::Brand, Align::Left);
                f.label("Automatic: Super on its own screen, Alt inside another desktop.", ct.loc.x, y0 + 86, 12.0, c::t_dim(), Face::Ui, Align::Left);
                let key = if cx.mod_super { "Super" } else { "Alt" };
                let mut rows: Vec<(String, String)> = cx
                    .binds
                    .iter()
                    .filter(|(_, cmd)| crate::state::which(cmd.split_whitespace().next().unwrap_or("")))
                    .map(|(k, cmd)| (k.to_ascii_uppercase().to_string(), crate::binds::label(cmd)))
                    .collect();
                rows.extend(SHORTCUTS.iter().map(|(k, w)| (k.to_string(), w.to_string())));
                rows.push(("=Your own".into(), "Type \u{201c}bind e glyde-files\u{201d} in the drive line; \u{201c}bind e off\u{201d} takes it away".into()));
                // as many as there are, in the room there is
                let room = cx.page.loc.y + cx.page.size.h - 24 - (y0 + 140);
                let step = (room / rows.len() as i32).clamp(20, 34);
                for (i, (k, what)) in rows.iter().enumerate() {
                    let y = y0 + 140 + i as i32 * step;
                    // "=" marks a key used alone
                    let chip = match k.strip_prefix('=') {
                        Some(alone) => alone.to_string(),
                        None => format!("{key} + {k}"),
                    };
                    let w = text.width(&chip, 12.0, Face::Ui) + 20;
                    let ch = (step - 4).min(24);
                    let r = Rect::new((ct.loc.x, y - ch / 2).into(), (w, ch).into());
                    f.label(chip, r.loc.x + 10, y, 12.0, c::t_text(), Face::Ui, Align::Left);
                    f.push(Draw::Round(r, 6, c::glass2()));
                    f.label(what.as_str(), ct.loc.x + 170, y, 13.0, c::t_dim(), Face::Ui, Align::Left);
                }
            }
            UPDATE => {
                let u = cx.updates;
                let head = match (&u.failed, &u.list) {
                    (Some(e), _) => e.clone(),
                    _ if u.looking && u.list.is_none() => "Looking for updates\u{2026}".into(),
                    (_, None) => "Not looked yet.".into(),
                    (_, Some(l)) if l.is_empty() => "Everything is up to date.".into(),
                    (_, Some(l)) if l.len() == 1 => "1 update is waiting.".into(),
                    (_, Some(l)) => format!("{} updates are waiting.", l.len()),
                };
                f.label(head, ct.loc.x, y0 + 8, 18.0, c::t_text(), Face::Ui, Align::Left);
                let deep = u.list.iter().flatten().any(|i| crate::update::deep(&i.name));
                let note = match () {
                    _ if u.restart => "The kernel was updated: restart to finish.",
                    _ if u.newer => "A new Glyde is installed: log out and in to use it.",
                    _ if deep => "The system's core is among them: restart afterwards.",
                    _ => "",
                };
                f.label(note, ct.loc.x, y0 + 36, 12.0, c::t_amber(), Face::Ui, Align::Left);
                let top = y0 + 206;
                let rows = ((page.loc.y + page.size.h - 24 - top) / 24).max(1);
                let cols = (ct.size.w / 380).max(1);
                let list = u.list.as_deref().unwrap_or(&[]);
                let room = (rows * cols) as usize;
                let shown = if list.len() > room { room - 1 } else { list.len() };
                for (i, item) in list.iter().take(shown).enumerate() {
                    let (x, y) = (ct.loc.x + i as i32 / rows * 380, top + i as i32 % rows * 24);
                    let name = c::fit(text, &item.name, 13.0, Face::Ui, 180);
                    f.label(name, x, y, 13.0, c::t_text(), Face::Ui, Align::Left);
                    let to = c::fit(text, &format!("{} > {}", item.from, item.to), 11.0, Face::Ui, 176);
                    f.label(to, x + 190, y, 11.0, c::t_faint(), Face::Ui, Align::Left);
                }
                if shown < list.len() {
                    let (x, y) = (ct.loc.x + shown as i32 / rows * 380, top + shown as i32 % rows * 24);
                    f.label(format!("and {} more", list.len() - shown), x, y, 13.0, c::t_dim(), Face::Ui, Align::Left);
                }
            }
            _ if self.section == SECTIONS.len() - 1 => {
                let mem = own_memory_mb().map(|m| format!("{m} MB")).unwrap_or("?".into());
                let lines = [
                    ("VERSION", format!("Glyde Desktop {}", env!("CARGO_PKG_VERSION"))),
                    ("MEMORY", format!("{mem} of its own (graphics drivers are shared with other apps)")),
                    ("SCREEN", format!("{} \u{00d7} {}", page.size.w + 16, page.size.h + 16 + crate::era::dash_h())),
                    ("SETTINGS FILE", "~/.config/glyde/glyde.conf".to_string()),
                ];
                for (i, (k, v)) in lines.iter().enumerate() {
                    let y = y0 + 20 + i as i32 * 54;
                    f.label(*k, ct.loc.x, y, 9.0, c::t_faint(), Face::Brand, Align::Left);
                    f.label(v.clone(), ct.loc.x, y + 20, 14.0, c::t_text(), Face::Ui, Align::Left);
                }
            }
            _ => {}
        }

        // close chip, top right
        if let Some((_, r)) = controls.iter().find(|(k, _)| *k == Control::Close) {
            let focus = focused == Some(Control::Close);
            f.label("ESC", r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2, 9.0, if focus { c::t_text() } else { c::t_dim() }, Face::Brand, Align::Center);
            f.push(Draw::Round(*r, 6, c::glass2()));
            f.push(Draw::Round(c::inflate(*r, 1), 7, if focus { c::red() } else { c::rule() }));
        }

        // the section list
        for (k, r) in &controls {
            let Control::Section(i) = k else { continue };
            let on = *i == self.section;
            let focus = Some(k) == focused.as_ref();
            let yc = r.loc.y + r.size.h / 2;
            f.label(SECTIONS[*i], r.loc.x + 22, yc, 14.0, if on { c::t_text() } else { c::t_dim() }, Face::Ui, Align::Left);
            if on {
                f.push(Draw::Round(Rect::new((r.loc.x + 6, yc - 8).into(), (3, 16).into()), 1, c::red()));
                f.push(Draw::Round(*r, 8, c::sel_bg()));
            } else if focus {
                f.push(Draw::Round(*r, 8, c::glass2()));
            }
        }
        f.label("SETTINGS", page.loc.x + if crate::era::now() == 1 { 64 } else { 36 }, page.loc.y + 44, 10.0, c::t_faint(), Face::Brand, Align::Left);
        f.push(Draw::Solid(Rect::new((page.loc.x + NAV_W, page.loc.y + 20).into(), (1, page.size.h - 40).into()), c::rule()));
        if crate::era::on() {
            f.push(Draw::Plate(crate::era::art("panel"), page, 84));
        } else {
            f.push(Draw::Round(page, c::RADIUS, c::glass()));
        }
    }
}

impl Desk {
    pub fn open_settings(&mut self, section: usize) {
        self.launcher = None;
        self.switcher = None;
        let mut s = Settings::open(section);
        // where the one in use is
        let at = s.walls().position(|w| w == self.config.wall());
        s.reveal(self.layout.windshield, at.unwrap_or(0) as i32);
        self.settings = Some(s);
        if section == NETWORK {
            self.network_look();
        }
        self.looked_at_updates(section);
        self.chrome.sweep();
        self.load_thumbs();
        self.needs_redraw = true;
    }

    /// The update page opens: a fresh look when there is none of the last ten minutes.
    fn looked_at_updates(&mut self, section: usize) {
        let fresh = self.updates.looked.is_some_and(|t| t.elapsed().as_secs() < 600);
        if section == UPDATE && !fresh {
            self.look_for_updates(false);
        }
    }

    pub fn close_settings(&mut self) {
        // thumbnails go with the page: nothing of it stays in memory
        self.settings = None;
        self.request_thumbs(Vec::new(), (0, 0));
        self.needs_redraw = true;
        self.show_current();
    }

    pub fn toggle_settings(&mut self) {
        if self.settings.is_some() {
            self.close_settings();
        } else {
            self.open_settings(0);
        }
    }

    pub fn settings_ctx(&self) -> Option<Ctx<'_>> {
        Some(Ctx {
            page: self.layout.windshield,
            wall: self.config.wall(),
            accent: &self.config.accent,
            mod_key: &self.config.mod_key,
            vol: self.chrome.vol,
            mod_super: self.mod_super,
            lock_after: self.config.lock_after,
            ignition: self.config.ignition,
            music: self.config.music,
            dashboard: self.config.dashboard,
            dash_top: self.config.dash_top,
            dash_clear: self.config.dash_clear,
            weather: &self.config.weather,
            binds: &self.config.binds,
            dress: self.config.dress,
            screens: &self.config.screens,
            scale: &self.config.scale,
            auto_scale: crate::scale::auto(self.pixels, self.screen_mm),
            axel_voice: &self.config.axel_voice,
            daily: self.config.updates,
            updates: &self.updates,
            brain: &self.config.brain,
            voice_ready: self.settings.as_ref().is_some_and(|s| s.section == AXEL) && crate::voice::ready(),
        })
    }

    fn settings_controls(&self) -> Vec<(Control, Rect)> {
        match (&self.settings, self.settings_ctx()) {
            (Some(s), Some(cx)) => s.controls(&cx),
            _ => Vec::new(),
        }
    }

    /// Mouse click on the page. Returns false when it missed every control.
    pub fn settings_click(&mut self, pos: smithay::utils::Point<i32, smithay::utils::Logical>) -> bool {
        let controls = self.settings_controls();
        let Some(i) = controls.iter().position(|(_, r)| c::inflate(*r, 4).contains(pos)) else { return false };
        let (k, r) = controls[i].clone();
        if let Some(s) = self.settings.as_mut() {
            s.focus = i;
        }
        match k {
            Control::Volume | Control::Brightness => {
                let v = ((pos.x - r.loc.x) as f32 / r.size.w as f32).clamp(0.0, 1.0);
                self.set_level(&k, v);
            }
            _ => self.settings_activate(k),
        }
        self.needs_redraw = true;
        true
    }

    fn set_level(&mut self, k: &Control, v: f32) {
        match k {
            Control::Volume => self.set_volume(v),
            Control::Brightness => {
                // never quite dark: the page must stay readable
                let v = v.max(0.02);
                self.meter_work(crate::gauges::Work::SetBrightness(v));
                if let Some(s) = self.settings.as_mut() {
                    s.brightness = Some(v);
                }
            }
            _ => {}
        }
        self.needs_redraw = true;
    }

    fn settings_activate(&mut self, k: Control) {
        match k {
            Control::Section(i) => {
                if let Some(s) = self.settings.as_mut() {
                    s.section = i;
                    s.focus = i;
                }
                self.section_entered(i);
            }
            Control::Close => self.close_settings(),
            Control::Theme(name) => self.set_theme(name),
            Control::Wall(w) => {
                // (the Living Road is the theme's own road)
                self.config.theme_road = w == Wall::Live("drive".into());
                // a period's photo stays the period's: the wallpaper of your own is kept for Today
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
                self.config.save();
                self.load_wallpaper();
            }
            Control::Accent(a) => {
                self.config.accent = a.into();
                c::set_accent(a);
                self.config.save();
                if self.config.dress && crate::nested().is_none() {
                    crate::dress::colours(&crate::config::folder());
                    crate::dress::icons(&crate::state::data_home());
                }
                self.chrome.sweep();
            }
            Control::Mute => self.toggle_mute(),
            Control::Ignition => {
                self.config.ignition = !self.config.ignition;
                self.config.save();
                if self.config.ignition {
                    self.ignition_start(true);
                }
            }
            Control::Dress => {
                self.config.dress = !self.config.dress;
                self.config.save();
                if crate::nested().is_none() {
                    let base = crate::config::folder();
                    if self.config.dress {
                        crate::dress::put_on(&base);
                        crate::dress::use_icons(&base, &crate::state::data_home());
                        crate::dress::use_dark(&base);
                    } else {
                        crate::dress::take_off(&base);
                        crate::dress::stop_icons(&base);
                        crate::dress::stop_dark(&base);
                    }
                }
            }
            Control::Daily => {
                self.config.updates = !self.config.updates;
                self.config.save();
            }
            Control::Look => self.look_for_updates(false),
            Control::Update => self.update_now(),
            Control::Report => self.report_problem(),
            Control::Dashboard => {
                self.config.dashboard = !self.config.dashboard;
                self.config.save();
            }
            Control::DashPlace(top) => self.set_dash_top(top),
            Control::DashClear => self.toggle_dash_clear(),
            Control::Music => {
                self.config.music = !self.config.music;
                self.config.save();
            }
            Control::Screens(s) => self.set_screens(s),
            Control::Scale(s) => self.set_scale(s),
            Control::AxelVoice(s) => {
                self.config.axel_voice = s.into();
                self.config.save();
                if s == "off" {
                    self.voice.hush();
                }
            }
            Control::LockAfter(m) => {
                self.config.lock_after = m;
                self.config.save();
            }
            Control::Mod(m) => {
                self.config.mod_key = m.into();
                self.config.save();
                self.apply_mod_key();
                let key = if self.mod_super { "Super" } else { "Alt" };
                self.say(&format!("Shortcuts now use {key}"));
            }
            Control::Radio(radio) => {
                let st = self.settings.as_ref().and_then(|s| s.net.clone()).unwrap_or_default();
                let on = if radio == crate::radio::Radio::Wifi { st.wifi_on } else { st.bt_on };
                self.radio_switch(radio, !on);
                // shown at once; read again when the radio has had a moment
                if let Some(n) = self.settings.as_mut().and_then(|s| s.net.as_mut()) {
                    if radio == crate::radio::Radio::Wifi { n.wifi_on = !on } else { n.bt_on = !on }
                }
            }
            Control::RadioList(radio) => {
                self.close_settings();
                self.open_radio(radio);
            }
            Control::Brain(id) => self.brain_chosen(id),
            Control::Volume | Control::Brightness => {}
        }
        self.needs_redraw = true;
    }

    /// A section was chosen: what it shows is read fresh.
    fn section_entered(&mut self, i: usize) {
        if let Some(s) = self.settings.as_mut() {
            if i == DISPLAY {
                s.brightness = brightness();
            }
        }
        if i == NETWORK {
            self.network_look();
        }
        self.looked_at_updates(i);
        self.load_thumbs_if_wallpaper();
    }

    /// Keys while settings are open. In the section list Up/Down pick a section and
    /// Right/Enter step into it; inside, the arrows move (Left/Right turn a level), Left at the
    /// first control goes back to the list. Esc closes.
    pub fn settings_key(&mut self, key: SettingsKey) {
        let controls = self.settings_controls();
        let Some(s) = self.settings.as_mut() else { return };
        // the section's own controls (not the list, not the close chip), in order
        let inner: Vec<usize> = (0..controls.len())
            .filter(|&i| !matches!(controls[i].0, Control::Section(_) | Control::Close))
            .collect();
        let current = controls.get(s.focus).map(|(k, _)| k.clone());
        let in_list = matches!(current, Some(Control::Section(_)));
        let pos = inner.iter().position(|&i| i == s.focus);
        match key {
            SettingsKey::Close => return self.close_settings(),
            SettingsKey::Move(d) if in_list => {
                let i = (s.focus as i32 + d).clamp(0, SECTIONS.len() as i32 - 1) as usize;
                s.focus = i;
                s.section = i;
                self.section_entered(i);
            }
            SettingsKey::Move(_) | SettingsKey::Side(_) if !in_list && s.section == WALLPAPER => {
                let page = self.layout.windshield;
                let (cols, _) = Settings::grid(page);
                let Some(p) = pos else { s.focus = s.section; self.needs_redraw = true; return };
                let i = s.scroll * cols + p as i32;
                let d = match key {
                    SettingsKey::Move(d) => d * cols,
                    SettingsKey::Side(d) => d,
                    _ => 0,
                };
                if d == -1 && i % cols == 0 {
                    s.focus = s.section;
                } else {
                    let n = (wallpaper::LIVE.len() + s.pictures.len()) as i32;
                    // up from the first row stays; down past the last goes to the last
                    let to = if i + d < 0 { i } else { (i + d).min(n - 1) };
                    s.reveal(page, to);
                    s.focus = inner[0] + (to - s.scroll * cols) as usize;
                }
                self.load_thumbs();
            }
            SettingsKey::Move(d) => {
                if let Some(p) = pos {
                    s.focus = inner[(p as i32 + d).clamp(0, inner.len() as i32 - 1) as usize];
                }
            }
            SettingsKey::Side(1) | SettingsKey::Go if in_list => {
                // step in: onto the chosen item if there is one, else the first
                let chosen = inner.iter().copied().find(|&i| {
                    let cx = (&self.config.wallpaper, self.config.accent.as_str(), self.config.mod_key.as_str());
                    match &controls[i].0 {
                        Control::Wall(w) => w == cx.0,
                        Control::Accent(a) => *a == cx.1,
                        Control::Mod(m) => *m == cx.2,
                        Control::Screens(s) => *s == self.config.screens,
                        Control::Scale(s) => *s == self.config.scale,
                        Control::AxelVoice(s) => *s == self.config.axel_voice,
                        Control::LockAfter(m) => *m == self.config.lock_after,
                        _ => false,
                    }
                });
                if let Some(i) = chosen.or(inner.first().copied()) {
                    s.focus = i;
                }
            }
            SettingsKey::Side(_) if in_list => {}
            SettingsKey::Side(d) => match current {
                Some(k @ (Control::Volume | Control::Brightness)) => {
                    let now = match k {
                        Control::Volume => self.chrome.vol.map(|v| if v.1 { 0.0 } else { v.0 }).unwrap_or(0.0),
                        _ => s.brightness.unwrap_or(0.0),
                    };
                    return self.set_level(&k, (now + d as f32 * 0.05).clamp(0.0, 1.0));
                }
                _ => match pos {
                    Some(0) if d < 0 => s.focus = s.section,
                    Some(p) => s.focus = inner[(p as i32 + d).clamp(0, inner.len() as i32 - 1) as usize],
                    None => s.focus = s.section,
                },
            },
            SettingsKey::Go => {
                if let Some(k) = current {
                    return self.settings_activate(k);
                }
            }
        }
        self.needs_redraw = true;
    }

    pub fn load_thumbs_if_wallpaper(&mut self) {
        if self.settings.as_ref().is_some_and(|s| s.section == WALLPAPER) {
            self.load_thumbs();
        }
    }

    /// Thumbnails of the pictures seen now (and the next rows), made in threads.
    fn load_thumbs(&mut self) {
        let page = self.layout.windshield;
        let Some(s) = self.settings.as_mut() else { return };
        let size = Settings::tile_size(page);
        let (cols, fit) = Settings::grid(page);
        let near: Vec<PathBuf> = s
            .walls()
            .skip((s.scroll * cols) as usize)
            .take((cols * (fit + 1)) as usize)
            .filter_map(|w| match w {
                Wall::Image(p) => Some(p),
                _ => None,
            })
            .collect();
        if s.thumbs.len() > KEEP_THUMBS {
            s.thumbs.retain(|p, _| near.contains(p));
        }
        let missing = near.into_iter().filter(|p| !s.thumbs.contains_key(p)).collect();
        self.request_thumbs(missing, size);
    }

    /// The wheel (in notches) or two fingers over the page: the wallpapers scroll.
    pub fn settings_scroll(&mut self, notches: f64) {
        let page = self.layout.windshield;
        let Some(s) = self.settings.as_mut().filter(|s| s.section == WALLPAPER) else { return };
        s.wheel += notches;
        let rows = s.wheel.trunc();
        s.wheel -= rows;
        let to = (s.scroll + rows as i32).clamp(0, s.max_scroll(page));
        if to != s.scroll {
            s.scroll = to;
            // the ring would stand on another picture
            s.focus = s.section;
            self.load_thumbs();
            self.needs_redraw = true;
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum SettingsKey {
    Move(i32),
    Side(i32),
    Go,
    Close,
}
