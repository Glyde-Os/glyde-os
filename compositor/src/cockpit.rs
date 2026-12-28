//! The cockpit: the windshield (one app, or driver + passenger side by side) and one dash.
//! Everything else speaks through the dash: gears by name, the drive line (launcher, math,
//! messages, AXEL) and the instruments. The scanner is a light along the dash's top edge.
//! Overlays only appear while used: the switcher (Mod held) and a gear's mirror (hover).

use std::time::{Duration, Instant};

use smithay::{
    desktop::Window,
    utils::{Logical, Point, Rectangle, Size},
    wayland::{compositor::with_states, shell::xdg::XdgToplevelSurfaceData},
};

use crate::{
    era::{self, dash_h, drive_h, tab_h, Hand},
    launcher::{Launcher, Row},
    text::{Face, Text},
};

pub type Rect = Rectangle<i32, Logical>;
pub type Rgba = [f32; 4];

// ---- palette (era.rs: every look has its own)
fn look() -> &'static era::Look {
    era::look()
}
pub fn bg() -> Rgba {
    era::rgba(look().bg)
}
pub fn glass() -> Rgba {
    era::rgba(look().glass)
}
pub fn glass2() -> Rgba {
    era::rgba(look().glass2)
}
pub fn rule() -> Rgba {
    era::rgba(look().rule)
}
pub fn amber() -> Rgba {
    era::rgba(look().amber)
}
pub fn t_text() -> [f32; 3] {
    era::rgb(look().text)
}
pub fn t_text_rgba() -> Rgba {
    era::rgba(look().text)
}
pub fn t_dim() -> [f32; 3] {
    era::rgb(look().dim)
}
fn t_dim_rgba() -> Rgba {
    era::rgba(look().dim)
}
pub fn t_faint() -> [f32; 3] {
    era::rgb(look().faint)
}
fn t_faint_rgba() -> Rgba {
    era::rgba(look().faint)
}
pub fn t_amber() -> [f32; 3] {
    era::rgb(look().amber)
}

/// Accent colours to choose from in settings: (config name, shown name, colour).
pub const ACCENTS: &[(&str, &str, [f32; 3])] = &[
    ("red", "Red", [1.0, 0.165, 0.122]),
    ("amber", "Amber", [1.0, 0.55, 0.08]),
    ("cyan", "Cyan", [0.1, 0.78, 1.0]),
    ("green", "Green", [0.2, 0.92, 0.42]),
    ("violet", "Violet", [0.66, 0.42, 1.0]),
    ("ice", "Ice", [0.82, 0.88, 1.0]),
    ("pink", "Pink", [1.0, 0.32, 0.62]),
    ("gold", "Gold", [1.0, 0.8, 0.22]),
    ("lime", "Lime", [0.68, 1.0, 0.18]),
    ("teal", "Teal", [0.1, 0.9, 0.74]),
    ("blue", "Blue", [0.27, 0.5, 1.0]),
    ("magenta", "Magenta", [0.94, 0.28, 1.0]),
];

static ACCENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Use the accent called `name` (red when unknown).
pub fn set_accent(name: &str) {
    let i = ACCENTS.iter().position(|a| a.0 == name).unwrap_or(0);
    ACCENT.store(i, std::sync::atomic::Ordering::Relaxed);
}

pub fn accent_rgb() -> [f32; 3] {
    if let Some((_, lamp)) = era::tint().filter(|_| era::on()) {
        return lamp;
    }
    if let Some(a) = look().accent {
        return era::rgb(a);
    }
    ACCENTS[ACCENT.load(std::sync::atomic::Ordering::Relaxed) % ACCENTS.len()].2
}
fn shade(k: f32) -> Rgba {
    let a = accent_rgb();
    if era::on() && k < 1.0 {
        // on paper (or black and gold): a wash of the accent, not its shadow
        return mix(glass(), [a[0], a[1], a[2], 1.0], k);
    }
    [a[0] * k, a[1] * k, a[2] * k, 1.0]
}
/// The accent itself: lit LEDs, the light, the lit gear.
pub fn red() -> Rgba {
    shade(1.0)
}
pub fn red_dim() -> Rgba {
    shade(0.227)
}
pub fn red_edge() -> Rgba {
    shade(0.35)
}
pub fn led_off() -> Rgba {
    shade(0.165)
}
fn light_base() -> Rgba {
    shade(0.10)
}
pub fn sel_bg() -> Rgba {
    mix(glass2(), red(), if era::on() { 0.13 } else { 0.07 })
}
pub fn t_red() -> [f32; 3] {
    accent_rgb()
}

// ---- sizes
const GAP: i32 = 8;
/// Side by side, the driver's usual part of the width, in percent.
pub const SPLIT: f32 = 57.0;
pub const RADIUS: i32 = 10;
pub const ROW_H: i32 = 36;
const HEAD_H: i32 = 24;
const PEEK_W: i32 = 300;
const CARD_GAP: i32 = 26;
const CARD_LABEL_H: i32 = 30;
const CARD_MAX_W: i32 = 520;

/// How long the light sweeps after a gear change.
const SWEEP: Duration = Duration::from_millis(1400);
const SWEEP_PASS: f32 = 0.7;
/// The amber pulse of a message, and how long the message stays.
const NOTIFY: Duration = Duration::from_millis(2400);
pub const MESSAGE_FOR: Duration = Duration::from_millis(4500);

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub size: Size<i32, Logical>,
    pub windshield: Rect,
    pub dash: Rect,
    pub drive: Rect,
    /// the dash along the top of the screen (Settings > Look); else along the bottom
    pub top: bool,
    /// the driver's width when the windshield is split (None: the usual share)
    pub driver_w: Option<i32>,
}

impl Layout {
    pub fn new(size: Size<i32, Logical>, top: bool) -> Self {
        let (w, h) = (size.w, size.h);
        let dash = Rect::new((0, if top { 0 } else { h - dash_h() }).into(), (w, dash_h()).into());
        let ws_y = if top { dash_h() + GAP } else { GAP };
        let windshield = Rect::new((GAP, ws_y).into(), ((w - 2 * GAP).max(1), (h - dash_h() - 2 * GAP).max(1)).into());
        let dw = (w * if era::on() { 25 } else { 30 } / 100).clamp(300, 520).min(w - 40).max(100);
        let drive = Rect::new(((w - dw) / 2, dash.loc.y + (dash_h() - drive_h()) / 2).into(), (dw, drive_h()).into());
        Self { size, windshield, dash, drive, top, driver_w: None }
    }

    /// Everything but the dash: where the road is seen.
    pub fn road(&self) -> Rect {
        let y = if self.top { dash_h() } else { 0 };
        Rect::new((0, y).into(), (self.size.w, self.size.h - dash_h()).into())
    }

    /// Where the car's dashboard ends: on the dash, or (the dash on top) at the bottom of the screen.
    pub fn car_bottom(&self) -> i32 {
        if self.top { self.size.h } else { self.dash.loc.y }
    }

    /// The edge of the dash that faces the road, where its light runs.
    pub fn edge_y(&self) -> i32 {
        if self.top { self.dash.loc.y + dash_h() - 2 } else { self.dash.loc.y }
    }

    /// A panel of height `h` from the drive line out onto the road: up from it, or down (the dash on top).
    pub fn from_drive(&self, h: i32) -> i32 {
        if self.top { self.drive.loc.y + self.drive.size.h + 10 } else { self.drive.loc.y - 10 - h }
    }

    /// The driver's seat, and the passenger's when the windshield is split.
    pub fn seats(&self, split: bool) -> (Rect, Option<Rect>) {
        let ws = self.windshield;
        if !split {
            return (ws, None);
        }
        let dw = self.driver_w.unwrap_or(((ws.size.w - GAP) as f32 * SPLIT / 100.0) as i32);
        let driver = Rect::new(ws.loc, (dw, ws.size.h).into());
        let passenger = Rect::new((ws.loc.x + dw + GAP, ws.loc.y).into(), (ws.size.w - dw - GAP, ws.size.h).into());
        (driver, Some(passenger))
    }

    /// The driver's width so both apps fit, given the least width each can take: the `share` wanted (percent),
    /// moved only as far as needed. Too wide for the screen together: shared by what they need.
    pub fn fit(&self, share: f32, driver: i32, passenger: i32) -> i32 {
        let total = (self.windshield.size.w - GAP).max(2);
        let (d, p) = (driver.max(0), passenger.max(0));
        if d + p > total {
            return ((d as i64 * total as i64 / (d + p) as i64) as i32).clamp(1, total - 1);
        }
        ((total as f32 * share / 100.0).round() as i32).clamp(d, total - p).clamp(1, total - 1)
    }

    /// The share (percent) that makes the driver `w` wide.
    pub fn share(&self, w: i32) -> f32 {
        let total = (self.windshield.size.w - GAP).max(2);
        (w as f32 * 100.0 / total as f32).clamp(20.0, 80.0)
    }

    /// Where each gear's card sits while switching: a centred grid, at most 5 across.
    pub fn switcher_cards(&self, n: usize) -> Vec<Rect> {
        if n == 0 {
            return Vec::new();
        }
        let ws = self.windshield;
        let cols = n.min(5) as i32;
        let rows = (n as i32 + cols - 1) / cols;
        let ratio = ws.size.h as f32 / ws.size.w as f32;
        let mut w = ((ws.size.w - CARD_GAP * (cols + 1)) / cols).min(CARD_MAX_W).max(40);
        let mut h = (w as f32 * ratio) as i32;
        let max_h = (ws.size.h - CARD_GAP * (rows + 1)) / rows - CARD_LABEL_H;
        if h > max_h {
            h = max_h.max(20);
            w = (h as f32 / ratio) as i32;
        }
        let total_h = rows * (h + CARD_LABEL_H) + (rows - 1) * CARD_GAP;
        let y0 = ws.loc.y + (ws.size.h - total_h) / 2;
        (0..n as i32)
            .map(|i| {
                let (r, c) = (i / cols, i % cols);
                let in_row = (n as i32 - r * cols).min(cols);
                let row_w = in_row * w + (in_row - 1) * CARD_GAP;
                let x0 = ws.loc.x + (ws.size.w - row_w) / 2;
                Rect::new((x0 + c * (w + CARD_GAP), y0 + r * (h + CARD_LABEL_H + CARD_GAP)).into(), (w, h).into())
            })
            .collect()
    }

    /// The results panel above the drive line: the panel, and each row with its section head (if it starts one).
    /// The results panel above the drive line: the rows seen from `top` on (at most SHOWN), each with
    /// its index in `rows` and its section's name where a section starts (or where the panel starts).
    pub fn results(&self, rows: &[Row], top: usize) -> (Rect, Vec<(usize, Option<&'static str>, Rect)>) {
        let x = self.drive.loc.x;
        let w = self.drive.size.w;
        let mut out = Vec::new();
        let mut h = 6;
        let mut last = "";
        for (i, r) in rows.iter().enumerate().skip(top).take(crate::launcher::SHOWN) {
            let head = (r.section() != last).then(|| r.section());
            if head.is_some() {
                h += HEAD_H;
                last = r.section();
            }
            out.push((i, head, h));
            h += ROW_H;
        }
        h += 6;
        let y = self.from_drive(h);
        let panel = Rect::new((x, y).into(), (w, h).into());
        let rows = out
            .into_iter()
            .map(|(i, head, dy)| (i, head, Rect::new((x + 6, y + dy).into(), (w - 12, ROW_H).into())))
            .collect();
        (panel, rows)
    }

    /// The gear's mirror: a live picture above its tab on the dash.
    pub fn peek(&self, tab: Rect) -> (Rect, Rect) {
        let ws = self.windshield;
        let th = PEEK_W * ws.size.h / ws.size.w.max(1);
        let pw = PEEK_W + 12;
        let ph = th + 12 + 26;
        let x = (tab.loc.x + tab.size.w / 2 - pw / 2).clamp(GAP, self.size.w - GAP - pw);
        let y = if self.top { self.dash.loc.y + dash_h() + 10 } else { self.dash.loc.y - 10 - ph };
        let panel = Rect::new((x, y).into(), (pw, ph).into());
        let thumb = Rect::new((x + 6, y + 6).into(), (PEEK_W, th).into());
        (panel, thumb)
    }

    /// The settings button on the dash, left of AXEL's box.
    pub fn settings_button(&self) -> Rect {
        if era::on() {
            return self.round_button(2);
        }
        let ab = self.axel_box();
        Rect::new((ab.loc.x - 16 - 26, ab.loc.y - 1).into(), (26, 26).into())
    }

    /// Claude's button, left of the settings.
    pub fn claude_button(&self) -> Rect {
        if era::on() {
            return self.round_button(3);
        }
        let b = self.settings_button();
        Rect::new((b.loc.x - 10 - 26, b.loc.y).into(), (26, 26).into())
    }

    /// The power button, in the corner.
    pub fn power_button(&self) -> Rect {
        if era::on() {
            return self.round_button(0);
        }
        let d = self.dash;
        Rect::new((d.loc.x + d.size.w - 12 - 26, d.loc.y + 13).into(), (26, 26).into())
    }

    /// A period dash: round buttons in a row, the first in the corner.
    fn round_button(&self, i: i32) -> Rect {
        let d = self.dash;
        Rect::new((d.loc.x + d.size.w - era::s(22) - era::s(34) - i * era::s(38), d.loc.y + (d.size.h - era::s(34)) / 2).into(), (era::s(34), era::s(34)).into())
    }

    fn axel_box(&self) -> Rect {
        if era::on() {
            return self.round_button(1);
        }
        let d = self.dash;
        Rect::new((self.power_button().loc.x - 14 - 26, d.loc.y + 14).into(), (26, 24).into())
    }
}

/// The app's icon on its dash tab, and the room around it
const TAB_ICON: i32 = 18;

/// Gear tabs on the dash: number, icon, name. Names shrink, then go, when there are many gears.
/// The last rectangle is the "+" tab.
pub fn gear_tabs(text: &Text, l: &Layout, names: &[String]) -> Vec<(Rect, String)> {
    let x0 = l.dash.loc.x + if era::on() { era::s(26) } else { 10 };
    let npx = era::tab_px();
    let (pad, gap) = if era::on() { (12, 6) } else { (12, 2) };
    let limit = l.drive.loc.x - 16 - 40;
    let y = l.dash.loc.y + (dash_h() - tab_h()) / 2;
    let layout = |max_name: Option<i32>| {
        let mut x = x0;
        let mut out = Vec::new();
        for (i, n) in names.iter().enumerate() {
            let num_w = text.width(&(i + 1).to_string(), 10.0, Face::Brand);
            let name = match max_name {
                Some(m) => fit(text, n, npx, Face::Ui, m),
                None => String::new(),
            };
            let name_w = if name.is_empty() { 0 } else { 8 + text.width(&name, npx, Face::Ui) };
            let w = pad + num_w + 8 + TAB_ICON + name_w + pad;
            out.push((Rect::new((x, y).into(), (w, tab_h()).into()), name));
            x += w + gap;
        }
        (out, x)
    };
    let (mut tabs, mut end) = layout(Some(160));
    if end > limit {
        (tabs, end) = layout(Some(80));
    }
    if end > limit {
        (tabs, end) = layout(None);
    }
    tabs.push((Rect::new((end, y).into(), (34, tab_h()).into()), "+".into()));
    tabs
}

pub struct Chrome {
    pub sweep_until: Instant,
    pub notify_until: Instant,
    /// the battery is being emptied, and at what percent that was last said
    pub on_battery: bool,
    pub bat_warned: u32,
    /// the car around the driver: when it came up, and until when it stays
    pub cabin_from: Instant,
    pub cabin_until: Instant,
    /// 0..1, written by the gauges timer
    pub cpu: f32,
    pub mem: f32,
    pub bat: Option<f32>,
    /// volume 0..1 and muted, if there is a sound server
    pub vol: Option<(f32, bool)>,
    /// signal 0..1 (wired = 1), None when offline
    pub net: Option<f32>,
    /// "HH:MM", written by the gauges timer
    pub clock: String,
    /// when things appeared, for their entrance (see `rise`)
    pub launcher_at: Instant,
    pub hover_at: Instant,
    pub switcher_at: Instant,
    pub message_until: Instant,
    pub calendar_at: Instant,
    /// the apps that just left their seats, fading out under the new ones
    pub shift: Option<Shift>,
}

pub struct Shift {
    pub at: Instant,
    pub ghosts: Vec<(usize, Rect)>,
}

/// Entrances: panels rise a little and fade in; a gear change crossfades.
pub const RISE: Duration = Duration::from_millis(170);
const RISE_PX: f32 = 14.0;
const CROSSFADE: Duration = Duration::from_millis(190);
/// Messages fade out at the end.
const FADE_OUT: Duration = Duration::from_millis(400);

const CABIN_UP: Duration = Duration::from_millis(650);
const CABIN_DOWN: Duration = Duration::from_millis(1400);

impl Chrome {
    /// The car around the driver comes up (if it isn't there) and stays this long.
    pub fn show_cabin(&mut self, stay: Duration, at_once: bool) {
        let now = Instant::now();
        let sunk = self.cabin_sunk(false);
        if sunk > 0.0 {
            // from where it is on its way down
            self.cabin_from = now - CABIN_UP.mul_f32(if at_once { 1.0 } else { (1.0 - sunk).clamp(0.0, 1.0) });
        }
        self.cabin_until = self.cabin_until.max(now + stay);
    }

    /// How far it has sunk away: 0 there, 1 gone.
    pub fn cabin_sunk(&self, stays: bool) -> f32 {
        if stays {
            return 0.0;
        }
        let soft = |k: f32| {
            let k = k.clamp(0.0, 1.0);
            k * k * (3.0 - 2.0 * k)
        };
        let now = Instant::now();
        let gone = now.saturating_duration_since(self.cabin_until).as_secs_f32() / CABIN_DOWN.as_secs_f32();
        if gone > 0.0 {
            return soft(gone);
        }
        1.0 - soft(now.saturating_duration_since(self.cabin_from).as_secs_f32() / CABIN_UP.as_secs_f32())
    }
}

/// 0 → 1 over `dur` from `at`, eased out (fast start, soft landing).
pub fn ease(at: Instant, dur: Duration) -> f32 {
    let p = (at.elapsed().as_secs_f32() / dur.as_secs_f32()).clamp(0.0, 1.0);
    1.0 - (1.0 - p).powi(3)
}

impl Default for Chrome {
    fn default() -> Self {
        let now = Instant::now();
        let past = now.checked_sub(Duration::from_secs(5)).unwrap_or(now);
        Self {
            sweep_until: now + SWEEP,
            notify_until: now,
            on_battery: false,
            bat_warned: 100,
            cabin_from: now,
            cabin_until: now,
            cpu: 0.0,
            mem: 0.0,
            bat: None,
            vol: None,
            net: Some(1.0),
            clock: String::new(),
            launcher_at: past,
            hover_at: past,
            switcher_at: past,
            message_until: past,
            calendar_at: past,
            shift: None,
        }
    }
}

impl Chrome {
    pub fn animating(&self) -> bool {
        let now = Instant::now();
        let moving = |at: Instant, d: Duration| now < at + d;
        now < self.sweep_until
            || now < self.notify_until
            || moving(self.launcher_at, RISE)
            || moving(self.hover_at, RISE)
            || moving(self.switcher_at, RISE)
            || moving(self.calendar_at, RISE)
            || self.shift.as_ref().map(|s| moving(s.at, CROSSFADE)).unwrap_or(false)
            || (now < self.message_until && now + FADE_OUT > self.message_until)
    }
    /// Before the seats change: the apps sitting now fade out under the new ones.
    pub fn crossfade(&mut self, ghosts: Vec<(usize, Rect)>) {
        self.shift = Some(Shift { at: Instant::now(), ghosts });
    }
    pub fn sweep(&mut self) {
        self.sweep_until = Instant::now() + SWEEP;
    }
    pub fn notify(&mut self) {
        self.notify_until = Instant::now() + NOTIFY;
        self.message_until = Instant::now() + MESSAGE_FOR;
    }
}

pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, 1.0]
}

pub fn inflate(r: Rect, d: i32) -> Rect {
    Rect::new((r.loc.x - d, r.loc.y - d).into(), (r.size.w + 2 * d, r.size.h + 2 * d).into())
}

/// Break `s` into lines of at most `max_w` pixels, at spaces.
pub fn wrap(text: &Text, s: &str, px: f32, face: Face, max_w: i32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if text.width(&next, px, face) > max_w && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            line = word.to_string();
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Black and gold: its drive line is lit paper in a dark look.
fn now_gold() -> bool {
    era::on() && !look().light
}

/// Cut `s` so it fits in `max_w` pixels, adding "…" when cut.
pub fn fit(text: &Text, s: &str, px: f32, face: Face, max_w: i32) -> String {
    if text.width(s, px, face) <= max_w {
        return s.to_string();
    }
    let mut out: String = s.to_string();
    while !out.is_empty() && text.width(&format!("{out}\u{2026}"), px, face) > max_w {
        out.pop();
    }
    format!("{}\u{2026}", out.trim_end())
}

/// Short name for an app: from its app id ("org.gnome.Calculator" → "Calculator"), else its title.
/// The app id a window gave ("firefox", "os.glyde.Files"), as it is.
pub fn window_app_id(w: &Window) -> String {
    let Some(top) = w.toplevel() else { return String::new() };
    with_states(top.wl_surface(), |states| {
        let data = states.data_map.get::<XdgToplevelSurfaceData>().unwrap().lock().unwrap();
        data.app_id.clone().unwrap_or_default().trim().to_string()
    })
}

pub fn window_app(w: &Window) -> String {
    let Some(top) = w.toplevel() else { return String::new() };
    let (id, title) = with_states(top.wl_surface(), |states| {
        let data = states.data_map.get::<XdgToplevelSurfaceData>().unwrap().lock().unwrap();
        (data.app_id.clone().filter(|a| !a.trim().is_empty()), data.title.clone())
    });
    let name = id
        .map(|a| a.rsplit('.').next().unwrap_or(&a).to_string())
        .or(title)
        .unwrap_or_else(|| "App".into());
    let mut c = name.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => name,
    }
}

/// A short form of a window title: "user@host: ~/Work/x" → "x", "Page — Firefox" → "Page".
fn short_title(t: &str) -> String {
    let t = t.trim();
    let t = [" \u{2014} ", " \u{2013} ", " - "]
        .iter()
        .find_map(|sep| t.split_once(sep).map(|(a, _)| a))
        .unwrap_or(t);
    // a shell prompt title, "user@host: ~/dir"
    let t = match t.split_once(':') {
        Some((who, dir)) if who.contains('@') && !who.contains(' ') => dir.trim(),
        _ => t,
    };
    let t = if t.contains('/') { t.trim_end_matches('/').rsplit('/').next().unwrap_or(t) } else { t };
    if t.is_empty() || t == "~" { "home".into() } else { t.to_string() }
}

const TERMINALS: &[&str] = &["foot", "footclient", "kitty", "alacritty", "ghostty", "wezterm", "konsole", "terminal", "xterm", "st"];

pub fn is_terminal(app: &str) -> bool {
    let a = app.to_lowercase();
    TERMINALS.iter().any(|t| a == *t || a.ends_with(&format!("-{t}")) || a.ends_with(t))
}

/// Dash names for all gears. A terminal is named by what runs in it ("htop") or else its
/// folder; other apps that appear twice are told apart by their titles, and by a number when
/// even those match. `running(i)` is the program in gear i's terminal, if not a shell.
pub fn gear_names(gears: &[Window], mut running: impl FnMut(usize) -> Option<String>) -> Vec<String> {
    let apps: Vec<String> = gears.iter().map(window_app).collect();
    let mut names: Vec<String> = apps
        .iter()
        .zip(gears)
        .enumerate()
        .map(|(i, (a, w))| {
            let term = is_terminal(a);
            if term {
                if let Some(p) = running(i) {
                    return p;
                }
            } else if apps.iter().filter(|b| *b == a).count() < 2 {
                return a.clone();
            }
            let t = short_title(&window_name(w));
            if t.eq_ignore_ascii_case(a) || (term && TERMINALS.contains(&t.to_lowercase().as_str())) {
                if term { "Terminal".into() } else { a.clone() }
            } else {
                t
            }
        })
        .collect();
    let copy = names.clone();
    let mut seen = std::collections::HashMap::<String, usize>::new();
    for n in names.iter_mut() {
        if copy.iter().filter(|m| *m == n).count() > 1 {
            let k = seen.entry(n.clone()).or_insert(0);
            *k += 1;
            if *k > 1 {
                *n = format!("{n} {k}");
            }
        }
    }
    names
}

/// The title the app gives itself (window_app when it has none).
pub fn window_name(w: &Window) -> String {
    let Some(top) = w.toplevel() else { return String::new() };
    with_states(top.wl_surface(), |states| {
        let data = states.data_map.get::<XdgToplevelSurfaceData>().unwrap().lock().unwrap();
        data.title.clone().filter(|t| !t.trim().is_empty())
    })
    .unwrap_or_else(|| window_app(w))
}

/// A line of text, already positioned (top-left).
pub struct Label {
    pub at: Point<i32, Logical>,
    pub text: String,
    pub px: f32,
    pub rgb: [f32; 3],
    pub face: Face,
}

/// One thing to draw. A frame is a list of these, front to back.
pub enum Draw {
    Solid(Rect, Rgba),
    /// rounded rectangle
    Round(Rect, i32, Rgba),
    /// corners of `rect` outside a radius, in the colour of what lies behind
    Caps(Rect, i32, Rgba),
    Text(Label),
    /// a gear's live picture, fitted into the rect
    Thumb(usize, Rect),
    /// the apps in their seats
    Apps,
    /// a dialog, where it is
    Dialog(usize),
    /// an app that just left its seat, drawn where it sat
    Ghost(usize, Rect),
    /// the wallpaper picture over the whole screen
    Wall(Rect),
    /// the Living Road
    /// the Living Road's picture: 0 the road, 1 the lake, 2 the lake standing still
    Road(Rect, u8),
    /// the car around the driver, in front of the road; the instruments' light
    Cabin(Rect),
    /// a picture's thumbnail (settings), when loaded
    Pic(std::path::PathBuf, Rect),
    /// an app's icon (by app id), when found
    Icon(String, Rect),
    /// a period theme's road
    Era(Rect),
    /// one of its pictures: filling the rect
    Art(String, Rect),
    /// its lower part, this full: a level in a glass
    Level(String, Rect, f32),
    /// a frame: corners this large as they are, the rest stretched
    Plate(String, Rect, i32),
    /// a hand on a dial: where it turns, its length, its angle (0 right, 90 down), its colour
    Hand(Hand, (f32, f32), f32, f32, [f32; 3]),
}

impl Draw {
    pub fn moved(self, dy: i32) -> Draw {
        if dy == 0 {
            return self;
        }
        let m = |r: Rect| Rect::new((r.loc.x, r.loc.y + dy).into(), r.size);
        match self {
            Draw::Solid(r, c) => Draw::Solid(m(r), c),
            Draw::Round(r, k, c) => Draw::Round(m(r), k, c),
            Draw::Caps(r, k, c) => Draw::Caps(m(r), k, c),
            Draw::Text(mut l) => {
                l.at.y += dy;
                Draw::Text(l)
            }
            Draw::Thumb(i, r) => Draw::Thumb(i, m(r)),
            Draw::Ghost(i, r) => Draw::Ghost(i, m(r)),
            Draw::Apps => Draw::Apps,
            Draw::Dialog(i) => Draw::Dialog(i),
            Draw::Wall(r) => Draw::Wall(r),
            Draw::Road(r, k) => Draw::Road(m(r), k),
            Draw::Cabin(r) => Draw::Cabin(m(r)),
            Draw::Pic(p, r) => Draw::Pic(p, m(r)),
            Draw::Icon(a, r) => Draw::Icon(a, m(r)),
            Draw::Era(r) => Draw::Era(m(r)),
            Draw::Art(a, r) => Draw::Art(a, m(r)),
            Draw::Level(a, r, k) => Draw::Level(a, m(r), k),
            Draw::Plate(a, r, e) => Draw::Plate(a, m(r), e),
            Draw::Hand(h, (x, y), l, d, c) => Draw::Hand(h, (x, y + dy as f32), l, d, c),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Frame<'t> {
    pub text: &'t Text,
    /// what to draw, with its opacity
    pub list: Vec<(Draw, f32)>,
    /// applied to everything pushed: for entrances
    pub alpha: f32,
    pub dy: i32,
}

impl Frame<'_> {
    pub fn push(&mut self, d: Draw) {
        if self.alpha > 0.0 {
            self.list.push((d.moved(self.dy), self.alpha));
        }
    }
    /// Everything pushed until `settle` rises into place and fades in, `p` = 0 → 1.
    /// Push with its own opacity (times the frame's).
    pub fn push_a(&mut self, d: Draw, a: f32) {
        if self.alpha * a > 0.0 {
            self.list.push((d.moved(self.dy), self.alpha * a));
        }
    }
    pub fn rise(&mut self, p: f32) {
        self.alpha = p;
        self.dy = ((1.0 - p) * RISE_PX).round() as i32;
    }
    pub fn settle(&mut self) {
        self.alpha = 1.0;
        self.dy = 0;
    }
    /// A panel's ground and edge: glass, or a period theme's paper with its border.
    pub fn panel(&mut self, r: Rect, radius: i32, fill: Rgba, edge: Rgba) {
        if era::on() {
            self.push(Draw::Plate(era::art("panel_s"), inflate(r, 6), 12));
            return;
        }
        self.push(Draw::Round(r, radius, fill));
        self.push(Draw::Round(inflate(r, 1), radius + 1, edge));
    }
    /// Text vertically centred on `yc`.
    #[allow(clippy::too_many_arguments)]
    pub fn label(&mut self, s: impl Into<String>, x: i32, yc: i32, px: f32, rgb: [f32; 3], face: Face, align: Align) {
        let s = s.into();
        if s.is_empty() {
            return;
        }
        let (px, face) = Text::legible(px, face);
        let w = self.text.width(&s, px, face);
        let h = self.text.line_height(px, face);
        let x = match align {
            Align::Left => x,
            Align::Center => x - w / 2,
            Align::Right => x - w,
        };
        self.push(Draw::Text(Label { at: (x, yc - h / 2).into(), text: s, px, rgb, face }));
    }
}

pub struct Greet<'a> {
    pub user: &'a str,
    pub session: &'a str,
    pub typed: usize,
    pub busy: bool,
    pub date: String,
}

pub enum WallView<'a> {
    Live(&'a str),
    Picture,
}

/// What the cockpit shows this frame.
pub struct View<'a> {
    pub layout: &'a Layout,
    /// the dash see-through
    pub dash_clear: bool,
    /// short name per gear
    pub names: &'a [String],
    /// per gear: its app id when its icon is ready to draw
    pub icons: &'a [Option<String>],
    /// per launcher row: its app's icon when it is ready to draw
    pub row_icons: &'a [Option<String>],
    /// signs beside the road: the middle of each panel and its width (pixels), its time and words
    pub signs: Vec<((f32, f32), f32, String, String)>,
    /// the focused app's own title, for the dash
    pub title: String,
    pub current: usize,
    pub passenger: Option<usize>,
    pub focus_right: bool,
    pub switcher: Option<usize>,
    pub launcher: Option<&'a Launcher>,
    pub hover: Option<usize>,
    pub message: Option<&'a str>,
    pub settings: Option<(&'a crate::settings::Settings, crate::settings::Ctx<'a>)>,
    /// the clock's calendar, what's on, and whether a calendar is given
    pub calendar: Option<(&'a crate::calendar::Cal, &'a crate::agenda::Agenda, bool)>,
    /// the login screen: who, which session, how many letters typed, waiting for greetd; the date
    pub greeter: Option<Greet<'a>>,
    /// behind everything: the live wallpaper's name, or the picture when it is loaded
    pub wall: WallView<'a>,
    pub mod_name: &'a str,
    /// messages not looked at yet, and do not disturb
    pub unread: usize,
    pub dnd: bool,
    /// the line between two apps: the pointer is on it, or drags it
    pub hover_seam: bool,
    pub hover_settings: bool,
    pub hover_claude: bool,
    pub hover_power: bool,
    pub home: bool,
    /// the processor's last half minute, the newest last (a period dashboard's recorder)
    pub load: [f32; 16],
    /// the cabin can be drawn here
    pub cabin: bool,
    /// the weather outside for the dash ("KOTKA 2°C CLOUDY"), when a place is chosen
    pub weather: Option<String>,
    pub cabin_stays: bool,
    pub look: crate::ignition::Look,
    /// the app in front has the whole screen
    pub full: bool,
    /// the dialogs on the screen, the frontmost first
    pub dialogs: Vec<(usize, Rect)>,
    /// AXEL's last exchange (question, answer or None while thinking), shown over an empty drive line
    pub axel: Option<(&'a str, Option<&'a str>)>,
    pub axel_busy: bool,
    /// AXEL speaking or the driver talking to him: how loud, and what the line says meanwhile
    pub voice: Option<(f32, Option<&'static str>)>,
}

/// Dialogs over a darkened screen, each in a thin frame.
fn dialogs(list: &[(usize, Rect)], over: Rect) -> Vec<(Draw, f32)> {
    let mut out = Vec::new();
    for (i, r) in list {
        out.push((Draw::Dialog(*i), 1.0));
        out.push((Draw::Round(*r, 12, glass()), 1.0));
        out.push((Draw::Round(inflate(*r, 1), 13, red_edge()), 1.0));
        out.push((Draw::Round(inflate(*r, 7), 18, [0.0, 0.0, 0.0, 1.0]), 0.35));
    }
    if !list.is_empty() {
        out.push((Draw::Solid(over, [0.0, 0.0, 0.0, 1.0]), 0.5));
    }
    out
}

pub fn paint(chrome: &Chrome, text: &Text, v: &View, t: f32) -> Vec<(Draw, f32)> {
    let l = v.layout;
    // the whole screen for one app: nothing of the cockpit
    if v.full && v.launcher.is_none() && v.switcher.is_none() && v.settings.is_none() {
        let mut all = Vec::new();
        if v.look.cover > 0.005 {
            all.push((Draw::Solid(Rect::new((0, 0).into(), l.size), [0.0, 0.0, 0.0, 1.0]), v.look.cover));
        }
        all.extend(dialogs(&v.dialogs, Rect::from_size(l.size)));
        all.push((Draw::Apps, 1.0));
        return all;
    }
    let mut f = Frame { text, list: Vec::with_capacity(160), alpha: 1.0, dy: 0 };
    // ---- switched off: dark over everything but the dash, which fades by itself
    if v.look.cover > 0.005 {
        f.push_a(Draw::Solid(l.road(), [0.0, 0.0, 0.0, 1.0]), v.look.cover);
    }
    let tabs = gear_tabs(text, l, v.names);
    let focused = if v.focus_right { v.passenger.unwrap_or(v.current) } else { v.current };

    // ---- the clock's calendar, in front of everything
    if let Some((cal, agenda, given)) = v.calendar {
        if let Some(p) = crate::calendar::panel(text, l, chrome) {
            f.rise(ease(chrome.calendar_at, RISE));
            crate::calendar::paint(&mut f, cal, agenda, p, given);
            f.settle();
        }
    }

    // ---- AXEL's answer, over the empty drive line
    let axel_panel = match (v.launcher, v.axel) {
        // only in AXEL's own line: the plain drive line always shows the apps
        (Some(lc), Some(ex)) if lc.axel_only && lc.query.trim().is_empty() && lc.plain() => Some(ex),
        _ => None,
    };
    if let Some((q, a)) = axel_panel {
        let w = (l.drive.size.w + 220).min(l.size.w - 2 * GAP);
        let x = l.drive.loc.x + l.drive.size.w / 2 - w / 2;
        let tw = w - 40;
        let lines = match a {
            Some(a) => wrap(text, a, 14.0, Face::Ui, tw),
            None => Vec::new(),
        };
        let lh = 22;
        let h = 18 + 18 + 24 + (lines.len().max(1) as i32) * lh + 16;
        let y = l.from_drive(h);
        let panel = Rect::new((x, y).into(), (w, h).into());
        f.label("AXEL", x + 20, y + 22, 9.0, t_red(), Face::Brand, Align::Left);
        let qline = fit(text, &format!("\u{201c}{q}\u{201d}"), 12.0, Face::Ui, tw - 60);
        f.label(qline, x + 72, y + 22, 12.0, t_dim(), Face::Ui, Align::Left);
        match a {
            Some(_) => {
                for (i, line) in lines.into_iter().enumerate() {
                    f.label(line, x + 20, y + 54 + i as i32 * lh, 14.0, t_text(), Face::Ui, Align::Left);
                }
            }
            None => {
                // thinking: a light running back and forth
                for i in 0..8 {
                    let p = ((t * 2.2).sin() * 0.5 + 0.5) * 7.0;
                    let k = (1.0 - (i as f32 - p).abs() / 2.5).clamp(0.0, 1.0);
                    f.push(Draw::Solid(Rect::new((x + 20 + i * 14, y + 50).into(), (10, 4).into()), mix(led_off(), red(), k)));
                }
            }
        }
        f.panel(panel, 12, glass(), red_edge());
    }

    // ---- results of the drive line (topmost)
    if let Some(lc) = v.launcher.filter(|_| axel_panel.is_none()) {
        if !lc.rows.is_empty() {
            f.rise(ease(chrome.launcher_at, RISE));
            let top = lc.view();
            let (panel, rows) = l.results(&lc.rows, top);
            // more than fit: a thin bar on the right, as long and as far down as the part seen
            let n = lc.rows.len();
            if n > rows.len() {
                let track = Rect::new((panel.loc.x + panel.size.w - 5, panel.loc.y + 10).into(), (2, panel.size.h - 20).into());
                let len = (track.size.h as usize * rows.len() / n).max(12) as i32;
                let at = ((track.size.h - len) as usize * top / (n - rows.len()).max(1)) as i32;
                f.push(Draw::Round(Rect::new((track.loc.x, track.loc.y + at).into(), (2, len).into()), 1, red_edge()));
            }
            for &(i, head, r) in rows.iter() {
                let (row, r, head) = (&lc.rows[i], &r, &head);
                let on = i == lc.selected;
                let yc = r.loc.y + r.size.h / 2;
                // the hint (a file's folder, a note's age) gets at most 40% of the row
                let hint = fit(text, &row.hint(), 11.0, Face::Ui, r.size.w * 2 / 5);
                let hint_w = if hint.is_empty() { 0 } else { text.width(&hint, 11.0, Face::Ui) + 20 };
                if !hint.is_empty() {
                    let right = if row.end_button().is_some() { chat_delete_rect(r).loc.x - 10 } else { r.loc.x + r.size.w - 12 };
                    f.label(hint, right, yc, 11.0, t_faint(), Face::Ui, Align::Right);
                }
                // a conversation: a delete button at the end (the first click asks)
                let hint_w = match row.end_button() {
                    Some((word, sure)) => {
                        let d = chat_delete_rect(r);
                        let (word, col, bg) = if sure { ("Sure?", t_red(), red_dim()) } else { (word, t_faint(), glass2()) };
                        f.label(word, d.loc.x + d.size.w / 2, yc, 11.0, col, Face::Ui, Align::Center);
                        f.push(Draw::Round(d, 6, bg));
                        hint_w + d.size.w + 8
                    }
                    None => hint_w,
                };
                let label_max = r.size.w - 60 - hint_w.max(48);
                let label = fit(text, &row.label(), 13.0, Face::Ui, label_max);
                let col = match row {
                    Row::Answer(_) => t_amber(),
                    Row::Note(n) if n.critical => t_red(),
                    _ if on => t_text(),
                    _ => t_dim(),
                };
                f.label(label, r.loc.x + 48, yc, 13.0, col, Face::Ui, Align::Left);
                let badge = Rect::new((r.loc.x + 10, yc - 13).into(), (26, 26).into());
                match v.row_icons.get(i).and_then(|a| a.as_ref()) {
                    // the app's own icon
                    Some(icon) => f.push_a(Draw::Icon(icon.clone(), badge), if on { 1.0 } else { 0.85 }),
                    None => {
                        f.label(row.badge(), badge.loc.x + 13, yc, 12.0, if on { t_red() } else { t_dim() }, Face::Ui, Align::Center);
                        f.push(Draw::Round(badge, 7, if on { red_dim() } else { glass2() }));
                    }
                }
                if on {
                    f.push(Draw::Round(*r, 8, sel_bg()));
                }
                if let Some(h) = head {
                    f.label(*h, r.loc.x + 12, r.loc.y - HEAD_H / 2 + 2, 9.0, t_faint(), Face::Brand, Align::Left);
                }
            }
            f.panel(panel, 12, glass(), rule());
            f.settle();
        }
    }

    // ---- a gear's mirror while the pointer is on its tab
    if let (Some(h), None, None) = (v.hover, v.switcher, v.launcher) {
        if h < v.names.len() && h != v.current && Some(h) != v.passenger {
            f.rise(ease(chrome.hover_at, RISE));
            let (panel, thumb) = l.peek(tabs[h].0);
            let name = format!("{}  {}", h + 1, v.names[h]);
            f.label(name, panel.loc.x + 10, panel.loc.y + panel.size.h - 13, 11.0, t_dim(), Face::Ui, Align::Left);
            f.push(Draw::Caps(thumb, 6, glass()));
            f.push(Draw::Thumb(h, thumb));
            f.push(Draw::Solid(thumb, bg()));
            f.panel(panel, 12, glass(), rule());
            f.settle();
        }
    }

    // ---- switcher: every gear as a live card over the windshield
    let switch_in = if v.switcher.is_some() { ease(chrome.switcher_at, RISE) } else { 0.0 };
    if let Some(sel) = v.switcher {
        f.rise(switch_in);
        let ws = l.windshield;
        f.label(
            format!("RELEASE {} TO DRIVE", v.mod_name),
            ws.loc.x + ws.size.w / 2,
            ws.loc.y + 26,
            9.0,
            t_faint(),
            Face::Brand,
            Align::Center,
        );
        for (i, card) in l.switcher_cards(v.names.len()).iter().enumerate() {
            let on = i == sel;
            let (cx, ly) = (card.loc.x + card.size.w / 2, card.loc.y + card.size.h + 18);
            let num = (i + 1).to_string();
            let name = fit(text, &v.names[i], 13.0, Face::Ui, card.size.w - 40);
            let nw = text.width(&num, 10.0, Face::Brand) + 8 + text.width(&name, 13.0, Face::Ui);
            let x = cx - nw / 2;
            f.label(num.clone(), x, ly, 10.0, if on { t_red() } else { t_faint() }, Face::Brand, Align::Left);
            let nx = x + text.width(&num, 10.0, Face::Brand) + 8;
            f.label(name, nx, ly, 13.0, if on { t_text() } else { t_dim() }, Face::Ui, Align::Left);
            let ring = if on { red() } else { rule() };
            f.push(Draw::Caps(*card, RADIUS, ring));
            f.push(Draw::Thumb(i, *card));
            f.push(Draw::Solid(*card, bg()));
            f.push(Draw::Round(inflate(*card, if on { 2 } else { 1 }), RADIUS + 2, ring));
        }
        f.push_a(Draw::Round(ws, RADIUS, bg()), 0.72);
        f.settle();
    }

    // ---- settings: a page in the windshield, in front of the apps
    let mut settings_in = 0.0;
    if let (Some((s, cx)), None) = (&v.settings, v.switcher) {
        settings_in = ease(s.opened, RISE);
        f.rise(settings_in);
        s.paint(&mut f, cx, t);
        f.settle();
    }

    // ---- the seats: soft corners over the apps
    let (driver, pass) = l.seats(v.passenger.is_some());
    let apps_shown = switch_in < 1.0 && settings_in < 1.0 && !v.names.is_empty() && !v.full && !v.home;
    // (still drawn while the switcher fades in over them)
    if switch_in < 1.0 && settings_in < 1.0 && (apps_shown || v.home || v.names.is_empty()) {
        let over = l.road();
        for (d, a) in dialogs(&v.dialogs, over) {
            f.push_a(d, a);
        }
    }
    if apps_shown {
        if let Some(p) = pass {
            // the line between them, to take hold of
            let left = driver.loc.x + driver.size.w;
            let (w, h) = if v.hover_seam { (4, 72) } else { (2, 36) };
            let grip = Rect::new((left + (p.loc.x - left - w) / 2, driver.loc.y + (driver.size.h - h) / 2).into(), (w, h).into());
            f.push(Draw::Round(grip, w / 2, if v.hover_seam { red() } else { [0.45, 0.43, 0.42, 0.8] }));
        }
        f.push(Draw::Caps(driver, RADIUS, bg()));
        if let Some(p) = pass {
            f.push(Draw::Caps(p, RADIUS, bg()));
        }
        // after a gear change the new apps fade in over the ones that left
        let fade = chrome.shift.as_ref().map(|s| (ease(s.at, CROSSFADE), s)).filter(|(p, _)| *p < 1.0);
        let seated = |g: usize| g == v.current || Some(g) == v.passenger;
        match fade {
            Some((p, shift)) => {
                f.alpha = p.max(0.02);
                f.push(Draw::Apps);
                f.settle();
                for &(g, r) in shift.ghosts.iter().filter(|(g, _)| !seated(*g) && *g < v.names.len()) {
                    f.push(Draw::Ghost(g, r));
                }
            }
            None => f.push(Draw::Apps),
        }
    }

    // ---- the dash
    f.alpha = v.look.dash;
    let d = l.dash;
    let mid = d.loc.y + dash_h() / 2;

    // the login screen: who logs in, and into what
    if let Some(g) = &v.greeter {
        let (a, b) = crate::greeter::tabs(text, l, g.user, g.session);
        let (ya, yb) = (a.loc.y + a.size.h / 2, b.loc.y + b.size.h / 2);
        let tile = Rect::new((a.loc.x + 12, ya - 11).into(), (22, 22).into());
        let initial: String = g.user.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
        f.label(initial, tile.loc.x + 11, ya, 11.0, t_red(), Face::Brand, Align::Center);
        f.push(Draw::Round(tile, 11, red_dim()));
        f.label(g.user, tile.loc.x + 22 + 8, ya, 13.0, t_text(), Face::Ui, Align::Left);
        f.push(Draw::Round(Rect::new((a.loc.x + 12, a.loc.y + a.size.h - 4).into(), (a.size.w - 24, 2).into()), 1, red()));
        f.label(g.session, b.loc.x + 14, yb, 12.0, t_dim(), Face::Ui, Align::Left);
        // (a small arrow down: there are others)
        for k in 0..4 {
            f.push(Draw::Solid(Rect::new((b.loc.x + b.size.w - 19 + k, yb - 2 + k).into(), (7 - 2 * k, 1).into()), t_faint_rgba()));
        }
        f.push(Draw::Round(b, 8, glass2()));
    }
    // gears by name
    let lit = v.switcher.unwrap_or(focused);
    for (i, (r, name)) in tabs.iter().enumerate().filter(|_| v.greeter.is_none()) {
        let yc = r.loc.y + r.size.h / 2;
        if i == v.names.len() {
            if era::on() {
                f.label("+", r.loc.x + r.size.w / 2, yc, 18.0, if v.hover == Some(i) { [1.0; 3] } else { era::rgb(look().dash_ink) }, Face::Ui, Align::Center);
                continue;
            }
            f.label("+", r.loc.x + r.size.w / 2, yc, 16.0, t_faint(), Face::Ui, Align::Center);
            if v.hover == Some(i) {
                f.push(Draw::Round(*r, 8, glass2()));
            }
            continue;
        }
        let on = i == lit;
        let seated = v.switcher.is_none() && (i == v.current || Some(i) == v.passenger);
        let num = (i + 1).to_string();
        let wears = era::on();
        // (an app in its seat has a lit plate too; the keyboard's has the accent's letters)
        let plate = on || seated;
        let pad = 12;
        let ink = match (wears, plate) {
            (true, true) => era::rgb(look().tab_on),
            (true, false) => era::rgb(look().tab_off),
            _ if on => t_text(),
            _ => t_dim(),
        };
        let num_ink = if wears { ink } else if on { t_red() } else { t_faint() };
        f.label(num.clone(), r.loc.x + pad, yc, 10.0, num_ink, Face::Brand, Align::Left);
        let ix = r.loc.x + pad + text.width(&num, 10.0, Face::Brand) + 8;
        let icon = Rect::new((ix, yc - TAB_ICON / 2).into(), (TAB_ICON, TAB_ICON).into());
        match v.icons.get(i).and_then(|a| a.as_ref()) {
            Some(app) => f.push_a(Draw::Icon(app.clone(), icon), if on || seated { 1.0 } else { 0.78 }),
            // no icon to be found: its first letter on a small tile
            None => {
                let letter: String = v.names[i].chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                f.label(letter, ix + TAB_ICON / 2, yc, 10.0, if on { t_text() } else { t_dim() }, Face::Ui, Align::Center);
                f.push(Draw::Round(icon, 5, glass2()));
            }
        }
        let nx = ix + TAB_ICON + 8;
        f.label(name.clone(), nx, yc, era::tab_px(), ink, Face::Ui, Align::Left);
        if wears {
            f.push_a(Draw::Plate(era::art(if plate { "tab_on" } else { "tab_off" }), *r, 20), if plate || v.hover == Some(i) { 1.0 } else { 0.92 });
            continue;
        }
        let under = Rect::new((r.loc.x + 12, r.loc.y + r.size.h - 4).into(), (r.size.w - 24, 2).into());
        if on {
            f.push(Draw::Round(under, 1, red()));
        } else if seated {
            f.push(Draw::Round(under, 1, t_faint_rgba()));
        }
        if v.hover == Some(i) {
            f.push(Draw::Round(*r, 8, glass2()));
        }
    }

    // the drive line
    let dr = l.drive;
    let wears = era::on();
    let lpx = era::line_px();
    let (ink, ink_dim) = (era::rgb(look().line), era::rgb(look().line_dim));
    let ink_title = if wears { ink_dim } else { [0.2, 0.19, 0.18] };
    let ink_note = if now_gold() { [0.60, 0.20, 0.05] } else { t_amber() };
    let ink_key = if wears { era::rgb(look().line_key) } else { t_faint() };
    let open = v.launcher.is_some();
    let dot = Rect::new((dr.loc.x + 14, mid - 3).into(), (7, 7).into());
    let tx = dr.loc.x + 31;
    let text_w = dr.size.w - 31 - 14;
    if let Some(lc) = v.launcher {
        // a password is dots
        let typed = match lc.secret.is_some() && !lc.show {
            true => "\u{2022}".repeat(lc.query.chars().count()),
            false => lc.query.clone(),
        };
        let q = fit(text, &typed, lpx, Face::Ui, text_w - 10);
        let qw = if q.is_empty() { 0 } else { text.width(&q, lpx, Face::Ui) };
        f.push(Draw::Solid(Rect::new((tx + qw + 2, mid - 8).into(), (2, 16).into()), if wears { era::rgba(look().line_key) } else { red() }));
        if q.is_empty() {
            // in a list, what just happened shows in place of the question
            let said = v.message.filter(|_| !lc.plain());
            let prompt = v.voice.and_then(|x| x.1).map(str::to_string).unwrap_or_else(|| lc.prompt());
            let hint = fit(text, said.unwrap_or(&prompt), lpx, Face::Ui, text_w - 18);
            f.label(hint, tx + 8, mid, lpx, if said.is_some() { ink_note } else { ink_dim }, Face::Ui, Align::Left);
        } else {
            f.label(q, tx, mid, lpx, ink, Face::Ui, Align::Left);
        }
    } else if let Some(g) = &v.greeter {
        let kw = text.width("ENTER", 9.0, Face::Ui) + 12;
        let kr = Rect::new((dr.loc.x + dr.size.w - 12 - kw, mid - 9).into(), (kw, 18).into());
        if g.busy {
            // greetd is checking: the light runs along the line
            for i in 0..10 {
                let p = ((t * 2.6).sin() * 0.5 + 0.5) * 9.0;
                let k = (1.0 - (i as f32 - p).abs() / 2.5).clamp(0.0, 1.0);
                f.push(Draw::Solid(Rect::new((tx + 8 + i * 14, mid - 2).into(), (10, 4).into()), mix(led_off(), red(), k)));
            }
        } else if g.typed > 0 {
            let dots = fit(text, &"\u{2022}".repeat(g.typed), 15.0, Face::Ui, text_w - kw - 30);
            let w = text.width(&dots, 15.0, Face::Ui);
            f.push(Draw::Solid(Rect::new((tx + w + 3, mid - 8).into(), (2, 16).into()), red()));
            f.label(dots, tx, mid, 15.0, ink, Face::Ui, Align::Left);
        } else {
            f.push(Draw::Solid(Rect::new((tx, mid - 8).into(), (2, 16).into()), red()));
            match v.message {
                Some(msg) => f.label(fit(text, msg, lpx, Face::Ui, text_w - kw - 30), tx + 8, mid, lpx, ink_note, Face::Ui, Align::Left),
                None => f.label(fit(text, &format!("Password for {}", g.user), lpx, Face::Ui, text_w - kw - 30), tx + 8, mid, lpx, ink_dim, Face::Ui, Align::Left),
            }
        }
        f.label("ENTER", kr.loc.x + kw / 2, mid, 9.0, ink_dim, Face::Ui, Align::Center);
        f.push(Draw::Round(kr, 4, glass2()));
        f.push(Draw::Round(inflate(kr, 1), 5, rule()));
    } else if let Some(msg) = v.message {
        let m = fit(text, msg, lpx, Face::Ui, text_w);
        let left = chrome.message_until.saturating_duration_since(Instant::now());
        f.alpha = (left.as_secs_f32() / FADE_OUT.as_secs_f32()).clamp(0.0, 1.0);
        f.label(m, tx, mid, lpx, ink_note, Face::Ui, Align::Left);
        f.alpha = v.look.dash;
    } else {
        // messages waiting: how many, and the key to see them, in amber; else the drive line's key
        let (key, key_ink) = match (v.unread, v.dnd) {
            (0, false) if crate::hints::learned() => (String::new(), ink_key),
            (0, false) => (format!("{}+SPACE", v.mod_name), ink_key),
            (0, true) => (format!("QUIET  {}+M", v.mod_name), ink_key),
            (n, _) => (format!("{n} NEW  {}+M", v.mod_name), ink_note),
        };
        let kw = if key.is_empty() { 0 } else { text.width(&key, if wears { 11.0 } else { 9.0 }, Face::Ui) + 12 };
        let kr = Rect::new((dr.loc.x + dr.size.w - 12 - kw, mid - 9).into(), (kw, 18).into());
        f.label(key.clone(), kr.loc.x + kw / 2, mid, if wears { 11.0 } else { 9.0 }, key_ink, Face::Ui, Align::Center);
        if key.is_empty() || wears {
        } else if v.dash_clear {
            f.push_a(Draw::Round(kr, 4, glass2()), 0.5);
        } else {
            f.push(Draw::Round(kr, 4, glass2()));
            f.push(Draw::Round(inflate(kr, 1), 5, if v.unread > 0 { mix(rule(), amber(), 0.5) } else { rule() }));
        }
        let hint = if v.names.is_empty() { "Where to?  Start an app" } else { "Where to?" };
        f.label(hint, tx, mid, lpx, ink_dim, Face::Ui, Align::Left);
        // the focused app's own title, quietly, after the prompt
        if !v.title.is_empty() && v.switcher.is_none() {
            let used = text.width(hint, lpx, Face::Ui) + 16;
            let room = dr.size.w - 31 - used - kw - 28;
            if room > 60 {
                let tt = fit(text, &v.title, 11.0, Face::Ui, room);
                f.label(tt, tx + used, mid, 11.0, ink_title, Face::Ui, Align::Left);
            }
        }
    }
    f.push(Draw::Round(dot, 3, if v.message.is_some() && !open { amber() } else if wears { era::rgba(look().line_key) } else { red() }));
    if wears {
        f.push(Draw::Plate(era::art("drive"), dr, 22));
    } else if v.dash_clear && !open {
        // see-through: the road shows through the drive line too
        f.push_a(Draw::Round(dr, drive_h() / 2, glass2()), 0.4);
    } else {
        f.push(Draw::Round(dr, drive_h() / 2, glass2()));
        f.push(Draw::Round(inflate(dr, 1), drive_h() / 2 + 1, if open { red_edge() } else { rule() }));
    }

    // instruments, right to left: AXEL, clock, battery, RAM, CPU
    let ab = l.axel_box();
    if era::on() {
        era_instruments(&mut f, chrome, v, t);
    } else {
    for col in 0..3 {
        for row in 0..4 {
            let r = Rect::new((ab.loc.x + 1 + col * 9, ab.loc.y + 1 + row * 6).into(), (6, 4).into());
            // thinking: the middle column pulses higher than the sides, like a voice
            let c = if let Some((level, _)) = v.voice {
                // a voice: the lights stand as high as it is loud, the middle column highest
                let shape = [0.72, 1.0, 0.8][col as usize];
                let wobble = 0.85 + 0.15 * (t * 9.0 + col as f32 * 2.1).sin();
                let lit = ((level * shape * wobble) * 4.0).round() as i32;
                if (3 - row) < lit.max(if level > 0.0 { 1 } else { 0 }) { red() } else { led_off() }
            } else if v.axel_busy {
                let level = (((t * 5.0 + col as f32 * 1.7).sin() * 0.5 + 0.5) * if col == 1 { 4.0 } else { 2.6 }).round() as i32;
                let lit = (3 - row) < level || (row as i32 - 1..=row as i32).contains(&(4 - level)) && level >= 2;
                if lit { red() } else { led_off() }
            } else if v.launcher.is_some_and(|lc| lc.axel_only) {
                // listening: a steady glow, the middle column a little higher
                let level = if col == 1 { 3 } else { 2 };
                if (3 - row) < level { mix(led_off(), red(), 0.55) } else { led_off() }
            } else {
                led_off()
            };
            f.push(Draw::Solid(r, c));
        }
    }
    if v.greeter.is_none() {
        let b = l.settings_button();
        let open = v.settings.is_some();
        for (i, knob) in [(0, 9), (1, 3), (2, 12)] {
            let y = b.loc.y + 7 + i * 6;
            f.push(Draw::Solid(Rect::new((b.loc.x + 5 + knob, y - 1).into(), (4, 4).into()), if open { red() } else { t_dim_rgba() }));
            f.push(Draw::Solid(Rect::new((b.loc.x + 5, y).into(), (16, 2).into()), if open { red_dim() } else { t_faint_rgba() }));
        }
        if open || v.hover_settings {
            f.push(Draw::Round(b, 6, glass2()));
        }
    }
    // power: a ring, open at the top, with a stroke in the gap
    {
        let b = l.power_button();
        let open = v.launcher.is_some_and(|lc| lc.power);
        let edge = if open { red() } else { t_dim_rgba() };
        let back = if open || v.hover_power { glass2() } else { glass() };
        let (x, y) = (b.loc.x + 5, b.loc.y + 5);
        f.push(Draw::Solid(Rect::new((x + 7, y - 1).into(), (2, 8).into()), edge));
        f.push(Draw::Solid(Rect::new((x + 5, y - 1).into(), (6, 5).into()), back));
        f.push(Draw::Round(Rect::new((x + 2, y + 2).into(), (12, 12).into()), 6, back));
        f.push(Draw::Round(Rect::new((x, y).into(), (16, 16).into()), 8, edge));
        if open || v.hover_power {
            f.push(Draw::Round(b, 6, glass2()));
        }
    }
    // Claude: a speech bubble, lit while a Claude is open
    if v.greeter.is_none() {
        let b = l.claude_button();
        let open = v.launcher.is_some_and(|lc| lc.claude.is_some());
        let live = v.names.iter().any(|n| n.split(' ').next() == Some("claude"));
        let edge = if open || live { red() } else { t_dim_rgba() };
        let bubble = Rect::new((b.loc.x + 3, b.loc.y + 4).into(), (20, 15).into());
        for i in 0..3 {
            f.push(Draw::Solid(Rect::new((bubble.loc.x + 4 + i * 5, bubble.loc.y + 6).into(), (3, 3).into()), edge));
        }
        f.push(Draw::Round(inflate(bubble, -1), 4, if open || v.hover_claude { glass2() } else { glass() }));
        f.push(Draw::Round(bubble, 5, edge));
        for i in 0..4 {
            f.push(Draw::Solid(Rect::new((bubble.loc.x + 5, bubble.loc.y + 15 + i).into(), (4 - i, 1).into()), edge));
        }
        if open || v.hover_claude {
            f.push(Draw::Round(b, 6, glass2()));
        }
    }
    for (kind, r) in instruments(text, l, chrome) {
        let x0 = r.loc.x;
        let meter = |f: &mut Frame, label: &str, value: f32, warn: &dyn Fn(i32, i32) -> bool| {
            let value = value + (v.look.needle - value) * v.look.override_by;
            let lit = (value * METER_N as f32).round() as i32;
            f.label(label, x0, mid - 8, 9.0, [0.62, 0.59, 0.57], Face::Brand, Align::Left);
            for i in 0..METER_N {
                let c = if i < lit { if warn(i, lit) { amber() } else { red() } } else { led_off() };
                f.push(Draw::Solid(Rect::new((x0 + i * 8, mid + 1).into(), (6, 8).into()), c));
            }
        };
        let high = |i: i32, _| i >= 8;
        match kind {
            Gauge::Clock => {
                let open = v.calendar.is_some();
                f.label(chrome.clock.clone(), x0, mid, 15.0, if open { t_red() } else { t_text() }, Face::Brand, Align::Left);
                if open {
                    f.push(Draw::Round(Rect::new((x0 - 8, mid - 14).into(), (r.size.w + 16, 28).into()), 6, glass2()));
                }
            }
            Gauge::Bat => meter(&mut f, "BAT", chrome.bat.unwrap_or(0.0), &|_, lit| lit <= 2),
            Gauge::Vol => match chrome.vol {
                Some((v, false)) => meter(&mut f, "VOL", v.min(1.0), &|_, _| false),
                _ => meter(&mut f, "MUTE", 0.0, &high),
            },
            Gauge::Net => match chrome.net {
                Some(q) => meter(&mut f, "NET", q.max(0.1), &|_, lit| lit <= 2),
                None => {
                    f.label("OFFLINE", x0, mid - 8, 9.0, t_amber(), Face::Brand, Align::Left);
                    for i in 0..METER_N {
                        f.push(Draw::Solid(Rect::new((x0 + i * 8, mid + 1).into(), (6, 8).into()), led_off()));
                    }
                }
            },
            Gauge::Ram => meter(&mut f, "RAM", chrome.mem, &high),
            Gauge::Cpu => meter(&mut f, "CPU", chrome.cpu, &high),
        }
    }
    }

    f.settle();

    // the light along the top edge: sweep (gear change), amber pulse (message), steady (listening)
    let now = Instant::now();
    if now < chrome.sweep_until {
        let phase = (t / SWEEP_PASS) % 2.0;
        let p = if phase < 1.0 { phase } else { 2.0 - phase };
        let centre = -0.1 + p * 1.2;
        let segs = 24;
        let seg_w = (d.size.w as f32 * 0.2 / segs as f32).max(1.0);
        for s in 0..segs {
            let off = (s as f32 - segs as f32 / 2.0) / (segs as f32 / 2.0);
            let x = (centre * d.size.w as f32 + off * d.size.w as f32 * 0.1) as i32;
            if x + (seg_w as i32) < 0 || x > d.size.w {
                continue;
            }
            let glow = 1.0 - off.abs();
            f.push(Draw::Solid(Rect::new((x, l.edge_y()).into(), (seg_w.ceil() as i32, 2).into()), mix(light_base(), red(), glow)));
        }
    }
    let base = if now < chrome.notify_until {
        let k = (chrome.notify_until - now).as_secs_f32();
        Some(mix(light_base(), amber(), 0.5 - 0.5 * (k * std::f32::consts::TAU / 1.2).cos()))
    } else if era::on() {
        None // the dash has an edge of its own
    } else if v.dash_clear {
        None // see-through: no steady line, only the passing sweep and a message's pulse
    } else if open {
        Some(red_dim())
    } else {
        Some(light_base())
    };
    if let Some(base) = base {
        f.push(Draw::Solid(Rect::new((d.loc.x, l.edge_y()).into(), (d.size.w, 2).into()), base));
    }
    // see-through (a double-click on the bar): no glass at all, so no band and no edge to see
    if era::on() {
        f.push_a(Draw::Art(era::art("dash"), d), v.look.dash);
        f.push(Draw::Solid(d, [0.0, 0.0, 0.0, 1.0]));
    } else if !v.dash_clear {
        f.push(Draw::Solid(d, glass()));
    }

    let d_top = l.car_bottom();
    // ---- the car around the driver, when the road is seen
    // (over any wallpaper: the Living Road, a picture or another live one)
    let road_seen = v.cabin && !(apps_shown && switch_in == 0.0 && settings_in == 0.0);
    let area = if era::on() { era_cabin_area(l.size, d_top) } else { crate::road::cabin_area(l.size, d_top) };
    // (sunk behind the dash: gone)
    let sunk = (chrome.cabin_sunk(v.cabin_stays) * area.size.h as f32).round() as i32;
    if road_seen && sunk < area.size.h && era::on() {
        f.dy = sunk;
        f.alpha = v.look.dash;
        era_cabin(&mut f, area, chrome, v);
        f.alpha = 1.0;
        f.settle();
    } else if road_seen && sunk < area.size.h {
        let hh = l.size.h as f32;
        f.dy = sunk;
        f.alpha = v.look.dash;
        // (at the places cabin.glsl draws them: x from the middle, up from the dash's lower edge)
        let at = |x: f32, up: f32| (l.size.w / 2 + (x * hh).round() as i32, d_top - (up * hh).round() as i32);
        let size = |k: f32| (k * hh).max(9.0);
        let pct = |v: f32| format!("{:.0}", v.clamp(0.0, 1.0) * 100.0);
        let mut put = |s: String, (x, y): (i32, i32), px: f32, rgb: [f32; 3], align: Align| f.label(s, x, y, px, rgb, Face::Brand, align);
        // the rings
        let (right, right_v) = match chrome.bat {
            Some(b) => ("BATTERY", b),
            None => ("NETWORK", chrome.net.unwrap_or(0.0)),
        };
        put(pct(chrome.cpu), at(-0.555, 0.142), size(0.026), t_text(), Align::Center);
        put("CPU %".into(), at(-0.555, 0.088), size(0.0085), t_dim(), Align::Center);
        put(pct(right_v), at(0.555, 0.142), size(0.026), t_text(), Align::Center);
        put(right.into(), at(0.555, 0.088), size(0.0085), t_dim(), Align::Center);
        // the readings
        let net = match chrome.net {
            Some(n) if n >= 1.0 => "WIRED".to_string(),
            Some(n) => format!("WI-FI {}", pct(n)),
            None => "OFF".to_string(),
        };
        let vol = match chrome.vol {
            Some((_, true)) => "MUTE".to_string(),
            Some((v, false)) => format!("{}%", pct(v)),
            None => "-".to_string(),
        };
        let rows = [("CPU", format!("{}%", pct(chrome.cpu))), ("MEMORY", format!("{}%", pct(chrome.mem))), ("NETWORK", net), ("VOLUME", vol)];
        for (k, (name, value)) in rows.into_iter().enumerate() {
            let up = 0.183 - 0.028 * k as f32;
            put(name.into(), at(-0.440, up), size(0.0095), t_dim(), Align::Left);
            put(value, at(-0.270, up), size(0.0095), t_text(), Align::Right);
        }
        // the graphs
        put("CPU LOAD".into(), at(-0.205, 0.190), size(0.009), t_text(), Align::Left);
        put("LAST 30 S".into(), at(0.205, 0.190), size(0.0085), t_dim(), Align::Right);
        put("DOWNLOAD".into(), at(-0.205, 0.120), size(0.0075), t_dim(), Align::Left);
        put("MEMORY".into(), at(0.010, 0.120), size(0.0075), t_dim(), Align::Left);
        // the time
        put(chrome.clock.clone(), at(0.355, 0.172), size(0.030), t_text(), Align::Center);
        put(crate::gauges::short_date(), at(0.355, 0.142), size(0.009), t_dim(), Align::Center);
        if let Some(w) = &v.weather {
            put(w.clone(), at(0.355, 0.120), size(0.0082), t_dim(), Align::Center);
        }
        f.alpha = 1.0;
        f.push(Draw::Cabin(area));
        f.settle();
    }

    // ---- starting or switched off: dark over the windshield
    if v.look.dark > 0.005 {
        f.push_a(Draw::Solid(l.road(), [0.0, 0.0, 0.0, 1.0]), v.look.dark);
    }

    // ---- the back: plain dark behind seated apps, else the wallpaper
    let full = Rect::new((0, 0).into(), l.size);
    if let Some(g) = &v.greeter {
        let ws = l.windshield;
        let cx = ws.loc.x + ws.size.w / 2;
        // (low in the sky, under where the moon and the sun go)
        let y = ws.loc.y + ws.size.h * 27 / 100;
        let px = (ws.size.h as f32 * 0.085).clamp(40.0, 96.0);
        f.alpha = v.look.dash;
        f.label(chrome.clock.clone(), cx, y, px, t_text(), Face::Brand, Align::Center);
        f.label(g.date.to_uppercase(), cx, y + (px * 0.78) as i32, (px * 0.15).max(10.0), t_dim(), Face::Brand, Align::Center);
        f.alpha = 1.0;
    }
    if v.greeter.is_none() && !crate::hints::learned() && (v.names.is_empty() || v.home) && v.settings.is_none() && v.launcher.is_none() && v.look.dark < 0.05 && !matches!(v.wall, WallView::Live("drive")) {
        let ws = l.windshield;
        let hint = format!("{} + SPACE", v.mod_name);
        f.label(hint, ws.loc.x + ws.size.w / 2, ws.loc.y + ws.size.h - 40, 10.0, t_dim(), Face::Brand, Align::Center);
    }
    if apps_shown && switch_in == 0.0 && settings_in == 0.0 {
        f.push(Draw::Solid(full, bg()));
    } else {
        match v.wall {
            WallView::Picture => f.push(Draw::Wall(full)),
            WallView::Live(name) => {
                // the words on the road's signs (the signs themselves are the road's)
                if name == "drive" && !era::on() {
                    for ((cx, cy), w, when, what) in &v.signs {
                        if *w < 52.0 {
                            continue;
                        }
                        let (x, y) = (cx.round() as i32, cy.round() as i32);
                        let big = (w * 0.17).clamp(8.0, 30.0);
                        let small = (w * 0.105).clamp(7.0, 19.0);
                        f.label(when.clone(), x, y - (w * 0.075) as i32, big, t_red(), Face::Brand, Align::Center);
                        let what = fit(text, what, small, Face::Ui, (w * 0.86) as i32);
                        f.label(what, x, y + (w * 0.115) as i32, small, t_text(), Face::Ui, Align::Center);
                    }
                }
                for (d, a) in crate::wallpaper::live(name, full, t, red()) {
                    f.push_a(d, a);
                }
            }
        }
    }

    f.list
}


/// What the pointer is over on the dash.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_titles() {
        assert_eq!(short_title("me@car: ~/Work/engine"), "engine");
        assert_eq!(short_title("anna@box:~"), "home");
        assert_eq!(short_title("Rust docs \u{2014} Mozilla Firefox"), "Rust docs");
        assert_eq!(short_title("htop"), "htop");
        assert!(is_terminal("Foot") && is_terminal("com.mitchellh.ghostty") && !is_terminal("Calculator"));
    }
}

/// A conversation's delete button, at the right end of its row in the list.
pub fn chat_delete_rect(r: &Rect) -> Rect {
    Rect::new((r.loc.x + r.size.w - 74, r.loc.y + 6).into(), (66, r.size.h - 12).into())
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DashHit {
    Gear(usize),
    Add,
    Drive,
    Axel,
    Gauge(Gauge),
    Settings,
    Claude,
    Power,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Gauge {
    Clock,
    Bat,
    Vol,
    Net,
    Ram,
    Cpu,
}

const METER_N: i32 = 10;
const METER_W: i32 = METER_N * 8 - 2;

/// How wide each is on a period dash, and how far from the next.
fn era_width(g: Gauge) -> i32 {
    let w = match g {
        Gauge::Clock => [74, 74, 80],
        Gauge::Bat => [52, 64, 54],
        Gauge::Vol => [66, 86, 52],
        Gauge::Net => [62, 64, 54],
        Gauge::Ram => [34, 64, 64],
        Gauge::Cpu => [72, 76, 64],
    };
    era::s(w[era::now().clamp(1, 3) - 1])
}

/// A period dash's own instruments: dials, a lamp, a glass of oil, and round buttons.
fn era_instruments(f: &mut Frame, chrome: &Chrome, v: &View, t: f32) {
    let l = v.layout;
    let e = era::now();
    let lk = look();
    let mid = l.dash.loc.y + l.dash.size.h / 2;
    let seen = |x: f32| x + (v.look.needle - x) * v.look.override_by;
    let button = |f: &mut Frame, r: Rect, name: &str, lit: bool, hover: bool| {
        f.push(Draw::Art(era::art(&format!("i_{name}{}", if lit { "_on" } else { "" })), r));
        if hover && !lit {
            f.push_a(Draw::Round(inflate(r, 2), era::s(19), [1.0, 0.95, 0.8, 1.0]), 0.35);
        }
    };
    // AXEL's lights: they blink while he speaks, listens or thinks
    let busy = match v.voice {
        Some((level, _)) => level > 0.04,
        None if v.axel_busy => (t * 5.0).sin() > 0.0,
        None => v.launcher.is_some_and(|lc| lc.axel_only),
    };
    button(f, l.axel_box(), "grid", busy, false);
    button(f, l.power_button(), "power", v.launcher.is_some_and(|lc| lc.power), v.hover_power);
    if v.greeter.is_none() {
        button(f, l.settings_button(), "set", v.settings.is_some(), v.hover_settings);
        let live = v.names.iter().any(|n| n.split(' ').next() == Some("claude"));
        button(f, l.claude_button(), "chat", live || v.launcher.is_some_and(|lc| lc.claude.is_some()), v.hover_claude);
    }
    let needle = era::rgb(lk.needle);
    let hands = era::rgb(lk.hands);
    // a round face filling its place, a little above the middle (its shadow is below), and its needle
    let dial = |f: &mut Frame, name: &str, r: Rect, value: f32, half: bool| {
        let w = r.size.w;
        let face = Rect::new((r.loc.x, mid - w / 2).into(), (w, w).into());
        let c = (face.loc.x as f32 + w as f32 / 2.0, face.loc.y as f32 + w as f32 / 2.0 - 1.0);
        let rad = w as f32 / 2.0 - if w > 40 { 2.0 } else { 1.5 };
        let (a0, a1) = if half { (-160.0, -20.0) } else { (-225.0, 45.0) };
        f.push(Draw::Hand(Hand::Needle, c, rad * 0.70, a0 + (a1 - a0) * seen(value).clamp(0.0, 1.0), needle));
        f.push(Draw::Art(era::art(name), face));
    };
    let small = |f: &mut Frame, s: String, x: i32, y: i32, px: f32| f.label(s, x, y, px, era::rgb(lk.dash_ink), Face::Ui, Align::Center);
    let pct = |x: f32| format!("{:.0}", x.clamp(0.0, 1.0) * 100.0);
    for (kind, r) in instruments(f.text, l, chrome) {
        let cx = r.loc.x + r.size.w / 2;
        match kind {
            Gauge::Clock if e == 3 => {
                // drums with the figures on them
                let x0 = r.loc.x;
                let mut x = x0;
                for ch in chrome.clock.chars() {
                    if ch == ':' {
                        f.label(":", x + era::s(4), mid - 1, era::sf(18.0), era::rgb(lk.dash_ink), Face::Brand, Align::Center);
                        x += era::s(8);
                        continue;
                    }
                    f.label(ch.to_string(), x + era::s(9), mid, era::sf(19.0), hands, Face::Brand, Align::Center);
                    f.push(Draw::Art(era::art("drum"), Rect::new((x - 1, mid - era::s(18)).into(), (era::s(20), era::s(36)).into())));
                    x += era::s(18);
                }
            }
            Gauge::Clock => {
                let face = Rect::new((r.loc.x, mid - era::s(37)).into(), (era::s(74), era::s(74)).into());
                let c = (cx as f32, mid as f32 - 1.0);
                let (h, m) = chrome.clock.split_once(':').and_then(|(h, m)| Some((h.parse::<f32>().ok()?, m.parse::<f32>().ok()?))).unwrap_or((0.0, 0.0));
                f.push(Draw::Hand(Hand::Minute, c, era::sf(23.5), m * 6.0 - 90.0, hands));
                f.push(Draw::Hand(Hand::Hour, c, era::sf(15.5), (h % 12.0 + m / 60.0) * 30.0 - 90.0, hands));
                f.push(Draw::Art(era::art("clock"), face));
            }
            Gauge::Cpu => dial(f, "cpu", r, chrome.cpu, false),
            Gauge::Net => dial(f, "net", r, chrome.net.unwrap_or(0.0), e > 1),
            Gauge::Ram if e == 1 => {
                // oil in a glass
                let x = cx - era::s(16);
                let k = seen(chrome.mem).clamp(0.04, 1.0);
                f.push(Draw::Art(era::art("glint"), Rect::new((x, mid - era::s(33)).into(), (era::s(32), era::s(66)).into())));
                f.push(Draw::Level(era::art("oil"), Rect::new((x + era::s(8), mid - era::s(21)).into(), (era::s(16), era::s(40)).into()), k));
                f.push(Draw::Art(era::art("sight"), Rect::new((x, mid - era::s(33)).into(), (era::s(32), era::s(66)).into())));
            }
            Gauge::Ram => dial(f, "ram", r, chrome.mem, false),
            Gauge::Bat if e == 1 => {
                // a lamp: its flame is the charge
                let k = seen(chrome.bat.unwrap_or(0.0)).clamp(0.0, 1.0);
                let s = 0.42 + 0.58 * k;
                let (w, h) = ((era::sf(52.0) * s) as i32, (era::sf(66.0) * s) as i32);
                let foot = mid + era::s(13);
                let low = !chrome.on_battery || k > 0.2 || (t * 3.0).sin() > -0.2;
                f.push(Draw::Art(era::art("lamp"), Rect::new((cx - era::s(26), mid - era::s(36)).into(), (era::s(52), era::s(66)).into())));
                if low {
                    f.push(Draw::Art(era::art("flame"), Rect::new((cx - w / 2, foot - h * 45 / 66).into(), (w, h).into())));
                }
            }
            Gauge::Bat => dial(f, "bat", r, chrome.bat.unwrap_or(0.0), true),
            Gauge::Vol => {
                let (vol, mute) = chrome.vol.unwrap_or((0.0, true));
                let vol = if mute { 0.0 } else { vol.min(1.0) };
                match e {
                    1 => {
                        small(f, if mute { "mute".into() } else { pct(vol) }, cx - era::s(4), mid + era::s(22), 9.0);
                        f.push_a(Draw::Art(era::art("horn"), Rect::new((r.loc.x, mid - era::s(30)).into(), (era::s(66), era::s(50)).into())), if mute { 0.45 } else { 1.0 });
                    }
                    2 => {
                        let top = mid - era::s(36);
                        f.push(Draw::Hand(Hand::Lever, (r.loc.x as f32 + era::sf(43.0), top as f32 + era::sf(50.0)), era::sf(49.0), -160.0 + 140.0 * vol, [0.906, 0.812, 0.557]));
                        f.push(Draw::Art(era::art("quad"), Rect::new((r.loc.x, top).into(), (era::s(86), era::s(66)).into())));
                    }
                    _ => {
                        let top = mid - era::s(31);
                        f.push(Draw::Hand(Hand::Mark, (r.loc.x as f32 + era::sf(26.0), top as f32 + era::sf(25.0)), era::sf(18.0), -225.0 + 270.0 * vol, era::rgb(lk.dash_ink)));
                        f.push(Draw::Art(era::art("knob"), Rect::new((r.loc.x, top).into(), (era::s(52), era::s(60)).into())));
                    }
                }
            }
        }
    }
    if e == 3 {
        // black plates with gold edges let into the metal
        let plate = |f: &mut Frame, x0: i32, x1: i32| f.push(Draw::Plate(era::art("plate"), Rect::new((x0, mid - era::s(34)).into(), (x1 - x0, era::s(70)).into()), 14));
        let all = instruments(f.text, l, chrome);
        if let (Some(a), Some(b)) = (all.last(), all.first()) {
            plate(f, a.1.loc.x - era::s(18), b.1.loc.x + b.1.size.w + era::s(18));
        }
        let first = if v.greeter.is_some() { l.axel_box() } else { l.claude_button() };
        plate(f, first.loc.x - era::s(14), l.dash.loc.x + l.dash.size.w - era::s(8));
        plate(f, l.drive.loc.x - era::s(20), l.drive.loc.x + l.drive.size.w + era::s(20));
        if v.greeter.is_none() {
            let tabs = gear_tabs(f.text, l, v.names);
            if let (Some(a), Some(b)) = (tabs.first(), tabs.last()) {
                plate(f, a.0.loc.x - era::s(18), b.0.loc.x + b.0.size.w + era::s(14));
            }
        }
    }
}

/// A period car's dashboard: how large a unit of its drawing is (look/eras/make.py: 1707 by 960).
fn era_unit(size: Size<i32, Logical>) -> f32 {
    (size.h as f32 / 960.0).min(size.w as f32 / 1707.0)
}
const ERA_CABIN: f32 = 215.0;

/// Where it is: over the road, down to the dash (`bottom`).
fn era_cabin_area(size: Size<i32, Logical>, bottom: i32) -> Rect {
    let h = ((ERA_CABIN * era_unit(size)).round() as i32).clamp(1, bottom.max(1));
    Rect::new((0, bottom - h).into(), (size.w, h).into())
}

/// The dashboard of a car of the period, the wheel before it and every instrument alive.
fn era_cabin(f: &mut Frame, area: Rect, chrome: &Chrome, v: &View) {
    let e = era::now();
    let lk = look();
    let u = era_unit(v.layout.size);
    let mid = v.layout.size.w as f32 / 2.0;
    let seen = |x: f32| (x + (v.look.needle - x) * v.look.override_by).clamp(0.0, 1.0);
    // a place in the drawing (x from the middle, y from the board's top) on the screen
    let px = |n: f32| (n * u).round() as i32;
    let at = |x: f32, y: f32| ((mid + x * u).round() as i32, area.loc.y + px(y));
    let rect = |x: f32, y: f32, w: f32, h: f32| Rect::new(at(x, y).into(), (px(w), px(h)).into());
    let needle = era::rgb(lk.needle);
    const TOP: f32 = 46.0;
    // a large round instrument: 156 by 158, its middle at 78, 77
    let hand = |f: &mut Frame, kind: Hand, x: f32, y: f32, len: f32, deg: f32, c: [f32; 3]| {
        f.push(Draw::Hand(kind, (mid + x * u, area.loc.y as f32 + y * u), len * u, deg, c));
    };
    let pos = [("big_cpu", -250.0), ("big_ram", -84.0), ("big_net", 296.0), ("big_bat", 460.0), ("big_clock", 624.0)];
    for (name, x) in pos {
        let r = rect(x - 78.0, TOP, 156.0, 158.0);
        let dial = |f: &mut Frame, value: f32| {
            // (a brass cap over the needle's middle)
            f.push(Draw::Art(era::art("hub"), rect(x - 8.0, TOP + 69.0, 16.0, 16.0)));
            hand(f, Hand::Needle, x, TOP + 77.0, 49.0, -225.0 + 270.0 * seen(value), needle);
        };
        match name {
            "big_cpu" => dial(f, chrome.cpu),
            "big_net" => dial(f, chrome.net.unwrap_or(0.0)),
            "big_ram" if e == 1 => {
                f.push(Draw::Art(era::art("big_glint"), r));
                f.push(Draw::Level(era::art("big_oil"), rect(x - 20.0, TOP + 24.0, 40.0, 94.0), seen(chrome.mem).max(0.03)));
            }
            "big_ram" => dial(f, chrome.mem),
            "big_bat" if e == 1 => {
                // the flame is the charge; it stands on the burner
                let s = (0.35 + 0.65 * seen(chrome.bat.unwrap_or(0.0))) * 1.55;
                f.push(Draw::Art(era::art("flame"), rect(x - 26.0 * s, TOP + 110.0 - 45.0 * s, 52.0 * s, 66.0 * s)));
            }
            "big_bat" => dial(f, chrome.bat.unwrap_or(0.0)),
            _ => {
                let (h, m) = chrome.clock.split_once(':').and_then(|(h, m)| Some((h.parse::<f32>().ok()?, m.parse::<f32>().ok()?))).unwrap_or((0.0, 0.0));
                // (black and gold: the bar's hands are for its drums)
                let c = if e == 3 { needle } else { era::rgb(lk.hands) };
                hand(f, Hand::Minute, x, TOP + 77.0, 50.0, m * 6.0 - 90.0, c);
                hand(f, Hand::Hour, x, TOP + 77.0, 33.0, (h % 12.0 + m / 60.0) * 30.0 - 90.0, c);
            }
        }
        f.push(Draw::Art(era::art(name), r));
    }
    // the sound: a horn, the throttle's lever, a knob
    let (vol, mute) = chrome.vol.unwrap_or((0.0, true));
    let vol = if mute { 0.0 } else { vol.min(1.0) };
    match e {
        2 => hand(f, Hand::Lever, 780.0, TOP + 104.0, 74.0, -160.0 + 140.0 * vol, [0.906, 0.812, 0.557]),
        3 => hand(f, Hand::Mark, 780.0, TOP + 68.0, 33.0, -225.0 + 270.0 * vol, era::rgb(lk.dash_ink)),
        _ => {}
    }
    f.push(Draw::Art(era::art("big_vol"), rect(710.0, TOP, 140.0, 158.0)));

    // the recorder: the pen's line over the last half minute, then the date and the weather
    let (x0, y0) = (8.0, 41.0);
    let ink = lk.text;
    let line = |f: &mut Frame, s: String, y: f32, size: f32, c: u32| {
        let s = fit(f.text, &s, (size * u).max(12.0), Face::Ui, px(176.0));
        let (x, y) = at(x0 + 100.0, y0 + y);
        f.label(s, x, y, (size * u).max(12.0), era::rgb(c), Face::Ui, Align::Center);
    };
    match &v.weather {
        Some(w) => {
            line(f, crate::gauges::long_date(), 121.0, 15.0, ink);
            line(f, w.clone(), 141.0, 13.0, lk.dim);
        }
        None => line(f, crate::gauges::long_date(), 131.0, 15.0, ink),
    }
    let (w, h) = (172.0, 78.0);
    let n = v.load.len();
    let step = 2.0 / u.max(0.4);
    let height = |x: f32| {
        let k = (x / w).clamp(0.0, 1.0) * (n - 1) as f32;
        let i = (k as usize).min(n - 2);
        let t = k - i as f32;
        let t = t * t * (3.0 - 2.0 * t);
        let value = (v.load[i] + (v.load[i + 1] - v.load[i]) * t).clamp(0.0, 1.0);
        y0 + 14.0 + 2.0 + (h - 5.0) * (1.0 - value)
    };
    let trace = era::rgba(if e == 1 { 0x8c2f1b } else { lk.needle });
    let mut x = 0.0;
    while x < w {
        let (a, b) = (at(x0 + 14.0 + x, height(x)), at(x0 + 14.0 + (x + step).min(w), height((x + step).min(w))));
        let (lo, hi) = (a.1.min(b.1), a.1.max(b.1));
        f.push(Draw::Solid(Rect::new((a.0, lo).into(), ((b.0 - a.0).max(1), hi - lo + 2).into()), trace));
        x += step;
    }
    f.push(Draw::Art(era::art("sheet"), rect(x0, y0, 200.0, 168.0)));

    f.push(Draw::Art(era::art("wheel"), rect(-880.0, 0.0, 560.0, ERA_CABIN)));
    f.push(Draw::Art(era::art("cabin"), area));
}

/// Where each instrument sits, right to left from AXEL's box. Ones that would run into the
/// drive line are left out (CPU first), so small screens keep the important ones.
pub fn instruments(text: &Text, l: &Layout, chrome: &Chrome) -> Vec<(Gauge, Rect)> {
    let floor = l.drive.loc.x + l.drive.size.w + 20;
    let mut out = Vec::new();
    let mut x = l.claude_button().loc.x - 16;
    let y = l.dash.loc.y + if era::on() { 4 } else { 6 };
    let h = dash_h() - if era::on() { 8 } else { 12 };
    if era::on() {
        let mut all = vec![Gauge::Clock, Gauge::Vol, Gauge::Net];
        if chrome.bat.is_some() {
            all.insert(1, Gauge::Bat);
        }
        all.extend([Gauge::Ram, Gauge::Cpu]);
        // (black and gold: between plates, with room for their edges)
        let gap = if era::now() == 3 { 6 } else { 8 };
        x -= if era::now() == 3 { 15 } else { 3 };
        for g in all {
            let w = era_width(g);
            if x - w < floor || (g == Gauge::Clock && chrome.clock.is_empty()) {
                continue;
            }
            out.push((g, Rect::new((x - w, y).into(), (w, h).into())));
            x -= w + gap;
        }
        return out;
    }
    if !chrome.clock.is_empty() {
        let w = text.width(&chrome.clock, 15.0, Face::Brand);
        out.push((Gauge::Clock, Rect::new((x - w, y).into(), (w, h).into())));
        x -= w + 22;
    }
    let mut meters = vec![Gauge::Vol, Gauge::Net];
    if chrome.bat.is_some() {
        meters.insert(0, Gauge::Bat);
    }
    meters.extend([Gauge::Ram, Gauge::Cpu]);
    for g in meters {
        if x - METER_W < floor {
            break;
        }
        out.push((g, Rect::new((x - METER_W, y).into(), (METER_W, h).into())));
        x -= METER_W + 18;
    }
    out
}

pub fn dash_hit(text: &Text, l: &Layout, chrome: &Chrome, names: &[String], pos: Point<i32, Logical>) -> Option<DashHit> {
    if !l.dash.contains(pos) {
        return None;
    }
    if l.drive.contains(pos) {
        return Some(DashHit::Drive);
    }
    if inflate(l.settings_button(), 4).contains(pos) {
        return Some(DashHit::Settings);
    }
    if inflate(l.power_button(), 6).contains(pos) {
        return Some(DashHit::Power);
    }
    if inflate(l.claude_button(), 4).contains(pos) {
        return Some(DashHit::Claude);
    }
    if inflate(l.axel_box(), 6).contains(pos) {
        return Some(DashHit::Axel);
    }
    if let Some((g, _)) = instruments(text, l, chrome).into_iter().find(|(_, r)| inflate(*r, 8).contains(pos)) {
        return Some(DashHit::Gauge(g));
    }
    let tabs = gear_tabs(text, l, names);
    tabs.iter().position(|(r, _)| r.contains(pos)).map(|i| if i == names.len() { DashHit::Add } else { DashHit::Gear(i) })
}

#[cfg(test)]
mod seat_tests {
    #[test]
    fn both_apps_fit() {
        let l = super::Layout::new((1280, 800).into(), false);
        let total = l.windshield.size.w - super::GAP;
        assert_eq!(l.fit(57.0, 300, 300), (total as f32 * 0.57).round() as i32);
        assert!(total - l.fit(57.0, 300, 600) >= 600);
        assert!(l.fit(57.0, 900, 300) >= 900);
        // too wide together: both still get a part
        let d = l.fit(57.0, 1200, 600);
        assert!(d > 600 && d < total);
        // dragged: where it was put, but never over what an app needs
        assert_eq!(l.fit(l.share(500), 300, 300), 500);
        assert_eq!(l.fit(l.share(300), 400, 300), 400);
        assert_eq!(l.share(5), 20.0);
    }
}
