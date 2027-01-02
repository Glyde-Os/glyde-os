//! The period themes: the road through the years. Each is a whole look: the dash of a car of its
//! time, a road drawn like the posters of its time, the letters, and the colours of every panel
//! (and of other programs, dress.rs). "today" is Glyde as it always was.
//!
//! The pictures (compositor/src/era) are drawn by look/eras/make.py. What moves is drawn live: the
//! ground by era.glsl, the trees and lamps by placing their pictures, the needles here.

use std::{
    collections::HashMap,
    sync::atomic::{AtomicUsize, Ordering},
};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                texture::{TextureBuffer, TextureRenderElement},
                Kind,
            },
            gles::{element::PixelShaderElement, GlesPixelProgram, GlesRenderer, GlesTexture, Uniform, UniformName, UniformType},
            ImportMem,
        },
    },
    utils::{Point, Rectangle, Size, Transform},
};

use crate::{
    cockpit::{Rect, Rgba},
    era_art::ART,
    render::CockpitElement,
    road::Scene,
};

/// (config name, shown name, what it is)
pub const ERAS: &[(&str, &str, &str)] = &[
    ("today", "Today", "Glyde as it was made: a night drive."),
    ("1900", "1900", "Varnished wood and brass, an oil lamp and a dirt track."),
    ("1910", "1910", "Black lacquer and white dials, telegraph poles and gravel."),
    ("1920", "1920", "Engine-turned metal, black and gold, the city at night."),
];

static ERA: AtomicUsize = AtomicUsize::new(0);

// ---- the photo's colours: a period photo on screen lends the bar its colours

/// (its shadows, middle, lights; its lamp colour), from the photo worn
static TINT: std::sync::Mutex<Option<([[f32; 3]; 3], [f32; 3])>> = std::sync::Mutex::new(None);
static TINT_GEN: AtomicUsize = AtomicUsize::new(0);

/// How strongly the bar's pictures take the photo's colours.
const TINT_MIX: f32 = 0.6;

pub fn set_tint(t: Option<([[f32; 3]; 3], [f32; 3])>) {
    let mut now = TINT.lock().unwrap();
    if *now != t {
        *now = t;
        TINT_GEN.fetch_add(1, Ordering::Relaxed);
    }
}
pub fn tint() -> Option<([[f32; 3]; 3], [f32; 3])> {
    *TINT.lock().unwrap()
}
fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}
/// The colours of a photo (RGBA pixels): its darkest, middle and lightest thirds, a little richer,
/// and its lamp colour: the most colourful of its bright parts.
pub fn tint_of(px: &[u8]) -> ([[f32; 3]; 3], [f32; 3]) {
    let mut c: Vec<[f32; 3]> = px.chunks_exact(4).step_by(53).map(|p| [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]).collect();
    if c.len() < 9 {
        return ([[0.1; 3], [0.5; 3], [0.9; 3]], [0.85, 0.65, 0.3]);
    }
    c.sort_by(|a, b| luma(*a).total_cmp(&luma(*b)));
    let mean = |s: &[[f32; 3]]| {
        let n = s.len() as f32;
        let m = s.iter().fold([0.0; 3], |m, c| [m[0] + c[0], m[1] + c[1], m[2] + c[2]]);
        let m = [m[0] / n, m[1] / n, m[2] / n];
        let l = luma(m);
        m.map(|v| (l + (v - l) * 1.35).clamp(0.0, 1.0))
    };
    let n = c.len();
    let three = [mean(&c[..n / 3]), mean(&c[n / 3..2 * n / 3]), mean(&c[2 * n / 3..])];
    let sat = |c: &[f32; 3]| c.iter().cloned().fold(0.0, f32::max) - c.iter().cloned().fold(1.0, f32::min);
    let mut bright: Vec<[f32; 3]> = c[n * 3 / 5..].to_vec();
    bright.sort_by(|a, b| sat(b).total_cmp(&sat(a)));
    let lamp = mean(&bright[..(bright.len() / 10).max(1)]);
    // a lamp too pale to see as a colour: the lights' own colour, made richer
    let lamp = if sat(&lamp) < 0.12 { three[2] } else { lamp };
    (three, lamp)
}
/// One picture pixel (straight alpha) in the photo's colours.
fn tinted(p: &mut [u8; 4], t: &[[f32; 3]; 3]) {
    let c = [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0];
    let l = luma(c);
    let (a, b, k) = if l < 0.5 { (t[0], t[1], l * 2.0) } else { (t[1], t[2], l * 2.0 - 1.0) };
    // the photo's colour, but at the picture's own lightness: the bar keeps its darks and its shine
    let to = [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k);
    let lift = l / luma(to).max(0.02);
    for i in 0..3 {
        let to = (to[i] * lift).min(1.0);
        p[i] = ((c[i] + (to - c[i]) * TINT_MIX).clamp(0.0, 1.0) * 255.0).round() as u8;
    }
}

/// 0 today, 1: 1900, 2: 1910, 3: 1920.
pub fn now() -> usize {
    ERA.load(Ordering::Relaxed)
}
/// A period theme is worn.
pub fn on() -> bool {
    now() > 0
}
pub fn known(name: &str) -> bool {
    ERAS.iter().any(|e| e.0 == name)
}
pub fn set(name: &str) {
    ERA.store(ERAS.iter().position(|e| e.0 == name).unwrap_or(0), Ordering::Relaxed);
}
/// "1900/": where its pictures are.
pub fn art(name: &str) -> String {
    format!("{}/{name}", ERAS[now()].0)
}

const fn hex(c: u32) -> [f32; 3] {
    [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}
pub const fn rgba(c: u32) -> Rgba {
    let [r, g, b] = hex(c);
    [r, g, b, 1.0]
}

/// The colours of one look.
pub struct Look {
    pub bg: u32,
    pub glass: u32,
    pub glass2: u32,
    pub rule: u32,
    pub amber: u32,
    pub text: u32,
    pub dim: u32,
    pub faint: u32,
    /// None: the accent the user chose
    pub accent: Option<u32>,
    /// dark letters on light paper
    pub light: bool,
    /// on the dash: an app's name, lit and not; the drive line's letters: typed, quiet, the key
    pub tab_on: u32,
    pub tab_off: u32,
    pub line: u32,
    pub line_dim: u32,
    pub line_key: u32,
    /// on the dash itself
    pub dash_ink: u32,
    /// the needles, and the clock's hands
    pub needle: u32,
    pub hands: u32,
    /// the families' names, for other programs
    pub ui: &'static str,
    pub brand: &'static str,
}

// Every period wears Today's dark windows and menus and the user's own accent (the user: not light
// paper, not faded, my colour kept); only the bar, dash, road, letters and photos are the period's.
const LOOKS: [Look; 4] = [
    Look {
        bg: 0x060607, glass: 0x0f0f12, glass2: 0x15151a, rule: 0x23232a, amber: 0xffa01a, text: 0xe8e4e0, dim: 0xa7a19a, faint: 0x79736e, accent: None, light: false,
        tab_on: 0xe8e4e0, tab_off: 0xa7a19a, line: 0xe8e4e0, line_dim: 0x79736e, line_key: 0x79736e, dash_ink: 0x79736e, needle: 0, hands: 0, ui: "", brand: "",
    },
    Look {
        bg: 0x060607, glass: 0x0f0f12, glass2: 0x15151a, rule: 0x23232a, amber: 0xffa01a, text: 0xe8e4e0, dim: 0xa7a19a, faint: 0x79736e, accent: None, light: false,
        tab_on: 0x8c2f1b, tab_off: 0x2c2418, line: 0x2c2418, line_dim: 0x7b6747, line_key: 0x8c2f1b, dash_ink: 0xf3d996, needle: 0x1d3f78, hands: 0x1d2f55, ui: "Elsie", brand: "Elsie Swash Caps",
    },
    Look {
        bg: 0x060607, glass: 0x0f0f12, glass2: 0x15151a, rule: 0x23232a, amber: 0xffa01a, text: 0xe8e4e0, dim: 0xa7a19a, faint: 0x79736e, accent: None, light: false,
        tab_on: 0x1f4231, tab_off: 0xe9d7ad, line: 0x1d1a16, line_dim: 0x75684f, line_key: 0x9e2f22, dash_ink: 0xe2c88e, needle: 0x9e2f22, hands: 0x1d1a16, ui: "Goudy Bookletter 1911", brand: "Federo",
    },
    Look {
        bg: 0x060607, glass: 0x0f0f12, glass2: 0x15151a, rule: 0x23232a, amber: 0xffa01a, text: 0xe8e4e0, dim: 0xa7a19a, faint: 0x79736e, accent: None, light: false,
        tab_on: 0x1a1206, tab_off: 0xeadfc6, line: 0x2a1a08, line_dim: 0x6b5127, line_key: 0x6b5127, dash_ink: 0xd9ae5f, needle: 0xff7a3c, hands: 0x14100a, ui: "Josefin Sans", brand: "Limelight",
    },
];

pub fn look() -> &'static Look {
    &LOOKS[now()]
}
pub fn rgb(c: u32) -> [f32; 3] {
    hex(c)
}

// ---- letters

pub const FONTS: [(&str, &[u8]); 6] = [
    ("Elsie.ttf", include_bytes!("../../look/eras/fonts/Elsie.ttf")),
    ("ElsieSwash.ttf", include_bytes!("../../look/eras/fonts/ElsieSwash.ttf")),
    ("Goudy1911.ttf", include_bytes!("../../look/eras/fonts/Goudy1911.ttf")),
    ("Federo.ttf", include_bytes!("../../look/eras/fonts/Federo.ttf")),
    ("JosefinSans-500.ttf", include_bytes!("../../look/eras/fonts/JosefinSans-500.ttf")),
    ("Limelight.ttf", include_bytes!("../../look/eras/fonts/Limelight.ttf")),
];

/// The two faces of the theme worn (for reading, for numbers and signs).
pub fn faces() -> Option<(&'static [u8], &'static [u8])> {
    let e = now();
    (e > 0).then(|| (FONTS[(e - 1) * 2].1, FONTS[(e - 1) * 2 + 1].1))
}

/// Other programs (the apps, the lock) find the letters through fontconfig: in the user's own fonts.
pub fn install_fonts(data: &std::path::Path) {
    let dir = data.join("fonts/glyde-themes");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    for (name, bytes) in FONTS {
        let p = dir.join(name);
        if !std::fs::metadata(&p).is_ok_and(|m| m.len() == bytes.len() as u64) {
            let _ = std::fs::write(&p, bytes);
        }
    }
}

/// A grey of Glyde's own (its luminance 0..1) in this look: from the paper to the ink.
pub fn grey(t: f32) -> [f32; 3] {
    let l = look();
    let view = if l.light { 0xfdf6e4 } else { l.bg };
    let stops: [(f32, [f32; 3]); 8] = [
        (0.045, hex(view)), (0.060, hex(l.glass)), (0.085, hex(l.glass2)), (0.145, hex(l.rule)), (0.45, hex(l.faint)), (0.63, hex(l.dim)), (0.88, hex(l.text)), (1.0, hex(l.text)),
    ];
    let i = stops.iter().rposition(|s| s.0 <= t).unwrap_or(0).min(stops.len() - 2);
    let (a, b) = (stops[i], stops[i + 1]);
    let k = ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    std::array::from_fn(|j| a.1[j] + (b.1[j] - a.1[j]) * k)
}

/// A style sheet of Glyde's with its greys turned into this look's.
pub fn recolour(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(i) = rest.find('#') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        let n = tail.chars().take_while(|c| c.is_ascii_hexdigit()).count();
        match (n, u32::from_str_radix(&tail[..n.min(6)], 16)) {
            (6, Ok(c)) => {
                let v = hex(c);
                let (hi, lo) = (v[0].max(v[1]).max(v[2]), v[0].min(v[1]).min(v[2]));
                let v = if hi - lo < 0.13 { grey(0.299 * v[0] + 0.587 * v[1] + 0.114 * v[2]) } else { v };
                let [r, g, b] = v.map(|x| (x * 255.0).round() as u8);
                out.push_str(&format!("#{r:02x}{g:02x}{b:02x}"));
            }
            _ => {
                out.push('#');
                out.push_str(&tail[..n]);
            }
        }
        rest = &tail[n..];
    }
    out.push_str(rest);
    out
}

/// The period worn, by its year.
pub fn year() -> Option<&'static str> {
    ["", "1900", "1910", "1920", "1930"].get(now()).copied().filter(|y| !y.is_empty())
}

/// The period's own photos, its wallpapers (~/.local/share/glyde/era/YEAR/), by name.
/// The period photos that come with Glyde (the package puts them here).
pub fn shipped_photos() -> std::path::PathBuf {
    std::env::var_os("GLYDE_ERA_PHOTOS").map(std::path::PathBuf::from).unwrap_or_else(|| "/usr/share/glyde/era".into())
}

/// The photos of the period worn: Glyde's own and your own (~/.local/share/glyde/era/YEAR), by name;
/// one of yours with the same name as one of Glyde's takes its place.
pub fn photos() -> Vec<std::path::PathBuf> {
    let Some(year) = year() else { return Vec::new() };
    let mut by_name = std::collections::BTreeMap::new();
    for dir in [shipped_photos().join(year), crate::state::data_home().join("glyde/era").join(year)] {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for p in entries.flatten().map(|e| e.path()) {
            let picture = p.extension().and_then(|x| x.to_str()).is_some_and(|x| ["jpg", "jpeg", "png"].contains(&x.to_ascii_lowercase().as_str()));
            if let (true, Some(name)) = (picture, p.file_name()) {
                by_name.insert(name.to_os_string(), p.clone());
            }
        }
    }
    by_name.into_values().collect()
}

// ---- the dash's measures

/// A period dash is drawn at this part of the size it was first drawn at (84 high): all of it
/// alike, its dials, knobs, plates and buttons.
pub const K: f32 = 56.0 / 84.0;
/// A measure of the first drawing, at the dash's size now.
pub fn s(x: i32) -> i32 {
    (x as f32 * K).round() as i32
}
pub fn sf(x: f32) -> f32 {
    x * K
}
pub fn dash_h() -> i32 {
    if on() { s(84) } else { 52 }
}
pub fn tab_h() -> i32 {
    [34, s(46), s(40), s(38)][now()]
}
pub fn drive_h() -> i32 {
    [34, 34, 32, 30][now()]
}
/// How large an app's name is on the dash.
pub fn tab_px() -> f32 {
    [13.0, 13.5, 14.0, 13.5][now()]
}
/// And the drive line's words.
pub fn line_px() -> f32 {
    [13.0, 13.5, 14.0, 13.0][now()]
}

// ---- pictures on the graphics chip

type Tex = TextureBuffer<GlesTexture>;

#[derive(Default)]
pub struct Art {
    era: usize,
    /// the photo's colours it was drawn in (TINT_GEN)
    tint: usize,
    tex: HashMap<(String, i32, i32), Tex>,
    needles: HashMap<(i32, i32, u8, [u8; 3]), Tex>,
    ground: Vec<PixelShaderElement>,
    wires: Vec<PixelShaderElement>,
    used: usize,
    program: Option<GlesPixelProgram>,
    failed: bool,
}

/// A hand on a dial, or a lever.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hand {
    Needle,
    Hour,
    Minute,
    /// a brass lever with a black knob
    Lever,
    /// a mark on a knob
    Mark,
}

fn find(name: &str) -> Option<&'static (&'static str, f32, &'static [u8])> {
    ART.iter().find(|a| a.0 == name)
}

/// The picture, shrunk to w by h pixels, its colours multiplied by its cover (as the chip wants them).
fn pixels(name: &str, w: i32, h: i32) -> Option<Vec<u8>> {
    let mut img = image::load_from_memory(find(name)?.2).ok()?.to_rgba8();
    // the photo's colours are for the bar and the dash; the themes' previews keep their own
    let t = tint().filter(|_| !name.ends_with("/card"));
    for p in img.pixels_mut() {
        if let Some((t, _)) = &t {
            tinted(&mut p.0, t);
        }
        let a = p.0[3] as u32;
        for c in &mut p.0[..3] {
            *c = (*c as u32 * a / 255) as u8;
        }
    }
    let (w, h) = (w.max(1) as u32, h.max(1) as u32);
    if (w, h) != img.dimensions() {
        let smooth = if w < img.width() { image::imageops::FilterType::CatmullRom } else { image::imageops::FilterType::Triangle };
        img = image::imageops::resize(&img, w, h, smooth);
        // (the filter can leave a colour brighter than its cover)
        for p in img.pixels_mut() {
            let a = p.0[3];
            for c in &mut p.0[..3] {
                *c = (*c).min(a);
            }
        }
    }
    Some(img.into_raw())
}

/// Its size in pixels as drawn.
fn size_of(name: &str) -> Option<(i32, i32, f32)> {
    let a = find(name)?;
    // (a PNG says its size in its first bytes)
    let n = |i: usize| i32::from_be_bytes([a.2[i], a.2[i + 1], a.2[i + 2], a.2[i + 3]]);
    Some((n(16), n(20), a.1))
}

fn upload(r: &mut GlesRenderer, px: &[u8], w: i32, h: i32) -> Option<Tex> {
    let tex = r.import_memory(px, Fourcc::Abgr8888, Size::from((w, h)), false).ok()?;
    Some(TextureBuffer::from_texture(r, tex, 1, Transform::Normal, None))
}

/// The part `src` of a picture, into `dst` (pixels).
fn piece(buf: &Tex, src: (f64, f64, f64, f64), dst: Rect, a: f32) -> CockpitElement {
    let at = Point::from((dst.loc.x as f64, dst.loc.y as f64));
    let src = Rectangle::new((src.0, src.1).into(), (src.2, src.3).into());
    CockpitElement::Wall(TextureRenderElement::from_texture_buffer(at, buf, (a < 1.0).then_some(a), Some(src), Some(dst.size), Kind::Unspecified))
}

/// Where things stand beside one road.
struct Beside {
    name: &'static str,
    /// how far apart, and how far on the first one stands
    gap: f32,
    from: f32,
    /// -1 left, 1 right, 0 both
    side: f32,
    /// from the road's middle in its half widths, and how much that changes from one to the next
    out: f32,
    vary: f32,
    /// its height at the picture's lower edge, in picture heights
    tall: f32,
    /// only some of them stand there, 0..1
    some: f32,
}
const fn b(name: &'static str, gap: f32, from: f32, side: f32, out: f32, vary: f32, tall: f32, some: f32) -> Beside {
    Beside { name, gap, from, side, out, vary, tall, some }
}

struct Place {
    /// the horizon, from the top
    hz: f32,
    /// the middle far away and near, the bend, the half width
    road: [f32; 4],
    beside: &'static [Beside],
    /// the car ahead: how near, where in its lane, its height as drawn
    car: (f32, f32, f32),
}

const PLACES: [Place; 3] = [
    Place {
        hz: 0.4896,
        road: [0.06, -0.06, 0.18, 0.54],
        beside: &[b("tree1", 12.0, 0.0, 0.0, 1.62, 0.25, 1.02, 0.86), b("tree2", 30.0, 5.0, 0.0, 2.9, 1.2, 0.62, 0.8), b("grass", 3.0, 1.0, 0.0, 1.35, 0.5, 0.085, 0.7)],
        car: (0.35, 0.02, 0.160),
    },
    Place {
        hz: 0.4854,
        road: [0.10, 0.02, -0.12, 0.56],
        beside: &[
            b("pole", 15.0, 0.0, 1.0, 1.75, 0.0, 1.0, 1.0), b("tree1", 20.0, 3.0, -1.0, 1.85, 0.5, 0.86, 0.9), b("tree2", 20.0, 13.0, -1.0, 2.0, 0.6, 0.78, 0.85),
            b("post", 7.5, 2.0, 0.0, 1.22, 0.0, 0.072, 1.0), b("farm", 75.0, 30.0, 0.0, 5.2, 1.5, 0.42, 1.0),
        ],
        car: (0.37, 0.03, 0.170),
    },
    Place {
        hz: 0.4896,
        road: [0.0, 0.0, 0.0, 0.62],
        beside: &[b("lamp_post", 15.0, 7.5, 0.0, 1.26, 0.0, 0.80, 1.0)],
        car: (0.40, 0.36, 0.196),
    },
];

/// (as era.glsl)
fn middle(r: [f32; 4], v: f32) -> f32 {
    let v1 = v.min(1.0);
    r[1] * v1 + r[0] * (1.0 - v1) + r[2] * (std::f32::consts::PI * v1.sqrt()).sin() * (1.0 - v1)
}
fn halfw(r: [f32; 4], v: f32) -> f32 {
    r[3] * v + 0.0025
}

fn pick(n: f32) -> f32 {
    ((n * 12.9898).sin() * 43758.547).fract().abs()
}

impl Art {
    /// Another theme: the last one's pictures leave the chip.
    fn fresh(&mut self) {
        let tint = TINT_GEN.load(Ordering::Relaxed);
        if self.era != now() || self.tint != tint || self.needles.len() > 160 || self.tex.len() > 260 {
            let program = self.program.take();
            *self = Art { era: now(), tint, program, failed: self.failed, ..Default::default() };
        }
    }
    pub fn frame(&mut self) {
        self.used = 0;
        self.fresh();
    }

    fn get(&mut self, r: &mut GlesRenderer, name: &str, w: i32, h: i32) -> Option<&Tex> {
        let key = (name.to_string(), w, h);
        if !self.tex.contains_key(&key) {
            let t = upload(r, &pixels(name, w, h)?, w.max(1), h.max(1))?;
            self.tex.insert(key.clone(), t);
        }
        self.tex.get(&key)
    }

    /// A picture filling `dst` (pixels).
    pub fn whole(&mut self, r: &mut GlesRenderer, name: &str, dst: Rect, a: f32, out: &mut Vec<CockpitElement>) {
        let (w, h) = (dst.size.w, dst.size.h);
        if w <= 0 || h <= 0 {
            return;
        }
        if let Some(t) = self.get(r, name, w, h) {
            out.push(piece(t, (0.0, 0.0, w as f64, h as f64), dst, a));
        }
    }

    /// Its part from `from` (0..1, from the top) down: a level in a glass.
    pub fn level(&mut self, r: &mut GlesRenderer, name: &str, dst: Rect, full: f32, a: f32, out: &mut Vec<CockpitElement>) {
        let h = (dst.size.h as f32 * full.clamp(0.0, 1.0)).round() as i32;
        if h > 0 {
            self.whole(r, name, Rect::new((dst.loc.x, dst.loc.y + dst.size.h - h).into(), (dst.size.w, h).into()), a, out);
        }
    }

    /// A frame: its corners (`edge` units) as they are, the rest stretched. `scale`: pixels a unit.
    #[allow(clippy::too_many_arguments)]
    pub fn frame9(&mut self, r: &mut GlesRenderer, name: &str, dst: Rect, edge: i32, scale: f64, a: f32, out: &mut Vec<CockpitElement>) {
        let Some((w, h, k)) = size_of(name) else { return };
        let to = |n: i32| ((n as f64 / k as f64) * scale).round().max(3.0) as i32;
        // (a plate lower than its picture, like a period dash's tabs: the picture made smaller, corners too)
        let fit = (dst.size.h as f64 / to(h) as f64).min(1.0);
        let (w, h) = (((to(w) as f64) * fit).round().max(3.0) as i32, ((to(h) as f64) * fit).round().max(3.0) as i32);
        let e = ((edge as f64 * scale * fit).round() as i32).min(w / 2 - 1).min(h / 2 - 1).min(dst.size.w / 2).min(dst.size.h / 2).max(1);
        let Some(t) = self.get(r, name, w, h) else { return };
        let (dx, dw) = ([dst.loc.x, dst.loc.x + e, dst.loc.x + dst.size.w - e], [e, dst.size.w - 2 * e, e]);
        let (dy, dh) = ([dst.loc.y, dst.loc.y + e, dst.loc.y + dst.size.h - e], [e, dst.size.h - 2 * e, e]);
        let (sx, sw) = ([0, e, w - e], [e, w - 2 * e, e]);
        let (sy, sh) = ([0, e, h - e], [e, h - 2 * e, e]);
        for j in 0..3 {
            for i in 0..3 {
                if dw[i] > 0 && dh[j] > 0 {
                    let d = Rect::new((dx[i], dy[j]).into(), (dw[i], dh[j]).into());
                    out.push(piece(t, (sx[i] as f64, sy[j] as f64, sw[i] as f64, sh[j] as f64), d, a));
                }
            }
        }
    }

    /// A hand of length `len` from (cx, cy), pixels; `deg`: 0 to the right, 90 down.
    #[allow(clippy::too_many_arguments)]
    pub fn hand(&mut self, r: &mut GlesRenderer, hand: Hand, (cx, cy): (f32, f32), len: f32, deg: f32, rgb: [f32; 3], a: f32, out: &mut Vec<CockpitElement>) {
        let n = (len * 2.0).ceil() as i32 + 6;
        let step = (deg * 2.0).round() as i32;
        let col = rgb.map(|c| (c * 255.0).round() as u8);
        let key = (n, step.rem_euclid(720), hand as u8, col);
        if !self.needles.contains_key(&key) {
            let px = draw_hand(hand, n, len, step as f32 / 2.0, col);
            let Some(t) = upload(r, &px, n, n) else { return };
            self.needles.insert(key, t);
        }
        let at = ((cx - n as f32 / 2.0).round() as i32, (cy - n as f32 / 2.0).round() as i32);
        out.push(piece(&self.needles[&key], (0.0, 0.0, n as f64, n as f64), Rect::new(at.into(), (n, n).into()), a));
    }

    /// A picture in a moving scene: any size, cut at `area`. (Kept at halves of its own size.)
    fn sprite(&mut self, r: &mut GlesRenderer, name: &str, (x, y, w, h): (f32, f32, f32, f32), area: Rect, a: f32, out: &mut Vec<CockpitElement>) {
        let Some((mut tw, mut th, _)) = size_of(name) else { return };
        if a <= 0.01 || w < 1.0 || h < 1.0 {
            return;
        }
        while tw as f32 >= w * 2.0 && tw > 4 && th > 4 {
            (tw, th) = (tw / 2, th / 2);
        }
        let rect = Rect::new((x.round() as i32, y.round() as i32).into(), ((w.round() as i32).max(1), (h.round() as i32).max(1)).into());
        let Some(seen) = rect.intersection(area) else { return };
        if seen.size.w <= 0 || seen.size.h <= 0 {
            return;
        }
        let Some(t) = self.get(r, name, tw, th) else { return };
        let (kx, ky) = (tw as f64 / rect.size.w as f64, th as f64 / rect.size.h as f64);
        let src = ((seen.loc.x - rect.loc.x) as f64 * kx, (seen.loc.y - rect.loc.y) as f64 * ky, seen.size.w as f64 * kx, seen.size.h as f64 * ky);
        out.push(piece(t, src, seen, a));
    }

    fn compile(&mut self, r: &mut GlesRenderer) {
        if self.program.is_some() || self.failed {
            return;
        }
        use UniformType::*;
        let names = [("u_dist", _1f), ("u_era", _1f), ("u_road", _4f), ("u_frame", _2f)].map(|(n, t)| UniformName::new(n, t));
        let own = std::env::var("GLYDE_ERA_GROUND").ok().and_then(|p| std::fs::read_to_string(p).ok());
        match r.compile_custom_pixel_shader(own.as_deref().unwrap_or(include_str!("era.glsl")), &names) {
            Ok(p) => self.program = Some(p),
            Err(e) => {
                tracing::warn!("the theme's road: {e:?}");
                self.failed = true;
            }
        }
    }

    /// The theme's road in `area` (pixels), front to back.
    /// `sign`: how far ahead the sign of the drive through time stands (0: none).
    pub fn scene(&mut self, r: &mut GlesRenderer, area: Rect, s: &Scene, sign: f32, out: &mut Vec<CockpitElement>) {
        let e = now();
        if e == 0 || area.size.w <= 0 || area.size.h <= 0 {
            return;
        }
        self.compile(r);
        let p = &PLACES[e - 1];
        let (w, h) = (area.size.w as f32, area.size.h as f32);
        let mut road = p.road;
        if e < 3 {
            road[0] += s.curve * 0.16;
            road[2] += s.curve * 0.10;
        }
        // (from the middle, from the top: in picture heights) → pixels
        let sx = |x: f32| area.loc.x as f32 + w / 2.0 + x * h;
        let sy = |y: f32| area.loc.y as f32 + y * h;

        // what stands beside the road, and the car ahead among it
        struct Thing {
            v: f32,
            name: String,
            at: (f32, f32, f32, f32),
            a: f32,
        }
        let mut things = Vec::new();
        for (k, t) in p.beside.iter().enumerate() {
            let Some((tw, th, _)) = size_of(&art(t.name)) else { continue };
            let first = ((s.dist - t.from) / t.gap).floor() + 1.0;
            for i in 0..((120.0 / t.gap) as i32).clamp(2, 40) {
                let n = first + i as f32;
                let ahead = n * t.gap + t.from - s.dist;
                let v = 2.6 / ahead.max(0.01) - 0.012;
                if !(0.016..=2.4).contains(&v) {
                    continue;
                }
                // the same one again when the road repeats
                let id = n.rem_euclid(2400.0 / t.gap);
                for side in [-1.0f32, 1.0] {
                    if t.side * side < 0.0 || pick(id * 3.1 + side * 5.7 + k as f32 * 17.0) > t.some {
                        continue;
                    }
                    let out_ = t.out + t.vary * pick(id * 7.3 + side * 2.9);
                    let x = middle(road, v) + side * out_ * halfw(road, v);
                    let tall = t.tall * v * (1.0 - 0.16 * pick(id * 1.7 + side) * (t.vary > 0.0) as i32 as f32);
                    let wide = tall * tw as f32 / th as f32;
                    let foot = p.hz + v * (1.0 - p.hz);
                    let a = ((v - 0.016) / 0.02).clamp(0.0, 1.0);
                    if t.name == "lamp_post" {
                        let g = tall * 0.95;
                        things.push(Thing { v: v + 0.0001, name: art("glow"), at: (sx(x - g / 2.0), sy(foot - tall * 0.93 - g / 2.0), g * h, g * h), a: a * 0.9 });
                    }
                    things.push(Thing { v, name: art(t.name), at: (sx(x - wide / 2.0), sy(foot - tall), wide * h, tall * h), a });
                }
            }
        }
        if let Some((tw, th, _)) = (sign > 0.0).then(|| size_of(&art("sign"))).flatten() {
            let v = 2.6 / sign.max(0.01) - 0.012;
            if (0.016..=2.4).contains(&v) {
                let tall = 0.95 * v;
                let wide = tall * tw as f32 / th as f32;
                let x = middle(road, v) + 1.5 * halfw(road, v) + wide * 0.35;
                let foot = p.hz + v * (1.0 - p.hz);
                let a = ((v - 0.016) / 0.02).clamp(0.0, 1.0);
                things.push(Thing { v, name: art("sign"), at: (sx(x - wide / 2.0), sy(foot - tall), wide * h, tall * h), a });
            }
        }
        if let Some((cw, ch, _)) = size_of(&art("car")) {
            let (v, k, tall) = p.car;
            // (the springs)
            let rough = [1.0, 0.7, 0.25][e - 1];
            let bob = ((s.time * 9.0).sin() * 0.6 + (s.time * 14.3).sin() * 0.4) * 0.0011 * rough;
            let sway = (s.time * 0.7).sin() * 0.06;
            let wide = tall * cw as f32 / ch as f32;
            let x = middle(road, v) + (k + sway * rough) * halfw(road, v);
            things.push(Thing { v, name: art("car"), at: (sx(x - wide / 2.0), sy(p.hz + v * (1.0 - p.hz) - tall + bob), wide * h, tall * h), a: 1.0 });
        }
        things.sort_by(|a, b| b.v.total_cmp(&a.v));
        for t in things {
            self.sprite(r, &t.name, t.at, area, t.a, out);
        }

        // the ground, and the wires over the sky
        let below = ((p.hz * h).round() as i32).clamp(0, area.size.h - 1);
        let i = self.used;
        self.used += 1;
        if let Some(program) = self.program.clone() {
            let u = |kind: f32| {
                vec![
                    Uniform::new("u_dist", s.dist.rem_euclid(1200.0 * 2.0)),
                    Uniform::new("u_era", kind),
                    Uniform::new("u_road", (road[0], road[1], road[2], road[3])),
                    Uniform::new("u_frame", (h, p.hz)),
                ]
            };
            if e == 2 {
                let half = Rect::new(area.loc, (area.size.w, (h * 0.62) as i32).into());
                if self.wires.len() <= i {
                    self.wires.push(PixelShaderElement::new(program.clone(), half, None, 1.0, u(12.0), Kind::Unspecified));
                }
                let last = self.wires.len() - 1;
                let el = &mut self.wires[i.min(last)];
                el.resize(half, None);
                el.update_uniforms(u(12.0));
                out.push(CockpitElement::Road(el.clone()));
            }
            let g = Rect::new((area.loc.x, area.loc.y + below).into(), (area.size.w, area.size.h - below).into());
            let solid = || Some(vec![Rect::from_size(g.size)]);
            if self.ground.len() <= i {
                self.ground.push(PixelShaderElement::new(program, g, solid(), 1.0, u(e as f32), Kind::Unspecified));
            }
            let last = self.ground.len() - 1;
            let el = &mut self.ground[i.min(last)];
            el.resize(g, solid());
            el.update_uniforms(u(e as f32));
            out.push(CockpitElement::Road(el.clone()));
        }

        // the sky: clouds going by, then the picture
        if e < 3 {
            let clouds: [(&str, f32, f32, f32); 4] = if e == 1 {
                [("cloud1", 0.10, 0.105, 0.145), ("cloud2", 0.62, 0.085, 0.115), ("cloud1", 1.02, 0.235, 0.080), ("cloud2", 1.42, 0.215, 0.095)]
            } else {
                [("cloud1", 0.15, 0.05, 0.20), ("cloud2", 0.75, 0.16, 0.15), ("cloud1", 1.15, 0.22, 0.15), ("cloud2", 1.65, 0.07, 0.18)]
            };
            let wide = w / h + 0.6;
            for (name, x, y, tall) in clouds {
                let name = art(name);
                let Some((cw, ch, _)) = size_of(&name) else { continue };
                // (the time wraps after half an hour, and the clouds just then are where they were)
                let x = (x + s.time / 1800.0 * wide * 3.0).rem_euclid(wide) - 0.6;
                self.sprite(r, &name, (area.loc.x as f32 + x * h, sy(y), tall * cw as f32 / ch as f32 * h, tall * h), area, 1.0, out);
            }
        }
        // the picture covers the area, its horizon on ours
        if let Some((bw, bh, _)) = size_of(&art("back")) {
            let k = (w / bw as f32).max(h / bh as f32);
            let (bw, bh) = (bw as f32 * k, bh as f32 * k);
            self.sprite(r, &art("back"), (area.loc.x as f32 + (w - bw) / 2.0, sy(p.hz) - p.hz * bh, bw, bh), area, 1.0, out);
        }
    }
}

/// A hand drawn into n by n pixels, its pivot in the middle.
fn draw_hand(hand: Hand, n: i32, len: f32, deg: f32, col: [u8; 3]) -> Vec<u8> {
    let (s, c) = deg.to_radians().sin_cos();
    let mid = n as f32 / 2.0;
    let mut px = vec![0u8; (n * n * 4) as usize];
    // along the hand (0 at the pivot, 1 at its tip) and across it, in lengths: how far inside, in pixels
    let inside = |x: f32, y: f32| -> (f32, [u8; 3]) {
        let (l, w) = (x * c + y * s, (-x * s + y * c).abs());
        let taper = |from: f32, to: f32, w0: f32, w1: f32| {
            let t = ((l - from) / (to - from)).clamp(0.0, 1.0);
            (w0 + (w1 - w0) * t - w).min(l - from).min(to - l)
        };
        match hand {
            Hand::Needle => (taper(-0.24 * len, len, 0.085 * len, 0.012 * len), col),
            Hand::Hour => (taper(-0.20 * len, len, 0.15 * len, 0.03 * len), col),
            Hand::Minute => (taper(-0.16 * len, len, 0.085 * len, 0.02 * len), col),
            Hand::Mark => (taper(0.42 * len, len, 0.07 * len, 0.07 * len), col),
            Hand::Lever => {
                let knob = 0.15 * len - ((l - 0.84 * len).powi(2) + w * w).sqrt();
                if knob > -0.5 { (knob, [0x1c, 0x18, 0x14]) } else { (taper(0.0, 0.86 * len, 0.045 * len, 0.045 * len), col) }
            }
        }
    };
    for y in 0..n {
        for x in 0..n {
            let (mut a, mut sum) = (0.0f32, [0.0f32; 3]);
            for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let (d, rgb) = inside(x as f32 + ox - mid, y as f32 + oy - mid);
                let k = (d + 0.5).clamp(0.0, 1.0) / 4.0;
                a += k;
                for j in 0..3 {
                    sum[j] += rgb[j] as f32 * k;
                }
            }
            let i = ((y * n + x) * 4) as usize;
            for j in 0..3 {
                px[i + j] = sum[j] as u8;
            }
            px[i + 3] = (a * 255.0) as u8;
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_has_its_parts() {
        for (i, e) in ERAS.iter().enumerate().skip(1) {
            for p in ["back", "dash", "tab_on", "tab_off", "drive", "car", "card", "panel", "panel_s", "cpu", "net", "cabin", "wheel", "hub", "sheet", "lock", "big_cpu", "big_ram", "big_net", "big_bat", "big_clock", "big_vol", "i_chat", "i_set_on", "i_grid", "i_power"] {
                let name = format!("{}/{p}", e.0);
                assert!(size_of(&name).is_some_and(|s| s.0 > 8 && s.1 > 8), "{name}");
            }
            for b in PLACES[i - 1].beside {
                assert!(find(&format!("{}/{}", e.0, b.name)).is_some(), "{}", b.name);
                // the road repeats after 2400: they must too
                assert_eq!(2400.0 % b.gap, 0.0, "{}", b.name);
            }
        }
        assert!(known("1910") && !known("1850"));
    }

    #[test]
    fn letters_can_be_read() {
        for l in &LOOKS {
            let lum = |c: u32| {
                let f = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
                let [r, g, b] = hex(c).map(f);
                0.2126 * r + 0.7152 * g + 0.0722 * b
            };
            let apart = |a: u32, b: u32| {
                let (a, b) = (lum(a), lum(b));
                (a.max(b) + 0.05) / (a.min(b) + 0.05)
            };
            assert!(apart(l.text, l.glass) > 9.0 && apart(l.dim, l.glass) > 5.0 && apart(l.faint, l.glass) > 3.9, "{:x}", l.glass);
        }
    }
}
