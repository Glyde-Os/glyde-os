//! The Living Road: a live wallpaper that is also the computer's state. The processor is the
//! speed, music lights the roadside, a message is a car overtaking, incoming data brightens the
//! city ahead, and the sky and the weather are the real ones outside. Drawn by one pixel shader
//! (road.glsl); it only runs while it can be seen.

use std::time::{Duration, Instant};

use smithay::{
    backend::renderer::{
        element::{memory::MemoryRenderBufferRenderElement, Kind},
        gles::{element::PixelShaderElement, GlesError, GlesPixelProgram, GlesRenderer, Uniform, UniformName, UniformType},
    },
    utils::{Point, Rectangle},
};

use crate::{cockpit::Rect, render::CockpitElement, shapes::Shapes};

const SOURCE: &str = include_str!("road.glsl");

pub fn compile(r: &mut GlesRenderer) -> Result<GlesPixelProgram, GlesError> {
    use UniformType::*;
    let names = [
        ("u_time", _1f),
        ("u_dist", _1f),
        ("u_head", _1f),
        ("u_curve", _1f),
        ("u_speed", _1f),
        ("u_lights", _1f),
        ("u_bass", _1f),
        ("u_level", _1f),
        ("u_pass", _1f),
        ("u_nocars", _1f),
        ("u_net", _1f),
        ("u_rain", _1f),
        ("u_snow", _1f),
        ("u_fog", _1f),
        ("u_night", _1f),
        ("u_sun", _2f),
        ("u_top", _3f),
        ("u_low", _3f),
        ("u_accent", _3f),
        ("u_signs", _3f),
        ("u_mode", _1f),
    ]
    .map(|(n, t)| UniformName::new(n, t));
    // development: try a changed shader without building
    match std::env::var("GLYDE_ROAD").ok().and_then(|p| std::fs::read_to_string(p).ok()) {
        Some(src) => r.compile_custom_pixel_shader(src, &names),
        None => r.compile_custom_pixel_shader(SOURCE, &names),
    }
}

const CABIN: &str = include_str!("cabin.glsl");

/// The graphs' readings, four to a uniform: CPU, the network, memory.
const HIST_NAMES: [&str; 12] = [
    "u_cpu0", "u_cpu1", "u_cpu2", "u_cpu3", "u_net0", "u_net1", "u_net2", "u_net3", "u_mem0", "u_mem1", "u_mem2", "u_mem3",
];

/// The car around the driver, drawn in front of the road.
pub fn compile_cabin(r: &mut GlesRenderer) -> Result<GlesPixelProgram, GlesError> {
    use UniformType::*;
    let names = [
        ("u_h", _1f),
        ("u_g", _3f),
        ("u_lit", _1f),
        ("u_lights", _1f),
        ("u_night", _1f),
        ("u_pass", _1f),
        ("u_time", _1f),
        ("u_dist", _1f),
        ("u_curve", _1f),
        ("u_low", _3f),
        ("u_accent", _3f),
        ("u_warn", _2f),
        ("u_level", _1f),
        ("u_bass", _1f),
        ("u_flow", _1f),
        ("u_vol", _1f),
        ("u_clock", _1f),
        ("u_shift", _1f),
    ]
    .map(|(n, t)| UniformName::new(n, t))
    .into_iter()
    .chain(HIST_NAMES.iter().map(|n| UniformName::new(*n, _4f)))
    .collect::<Vec<_>>();
    match std::env::var("GLYDE_CABIN").ok().and_then(|p| std::fs::read_to_string(p).ok()) {
        Some(src) => r.compile_custom_pixel_shader(src, &names),
        None => r.compile_custom_pixel_shader(CABIN, &names),
    }
}

/// The cabin's shape, as in cabin.glsl: its height, the instruments' middles above its lower edge
/// and their radii, in picture heights. The big one, the left and the right.
const CABIN_H: f32 = 0.258;
/// Nothing is seen through it: below this anywhere, and below that in the middle this far out.
const CABIN_SOLID: f32 = 0.205;

/// Where it is drawn: at the bottom of the windshield (`bottom`) of a picture this big.
pub fn cabin_area(size: smithay::utils::Size<i32, smithay::utils::Logical>, bottom: i32) -> Rect {
    let h = ((size.h as f32 * CABIN_H).ceil() as i32).min(bottom).max(1);
    Rect::new((0, bottom - h).into(), (size.w, h).into())
}

/// The parts of it that hide the road (from its own corner).
pub fn cabin_solid(area: Rect, height: i32) -> Vec<Rect> {
    // the dash covers at least this much along the bottom
    let low = ((height as f32 * CABIN_SOLID) as i32).min(area.size.h);
    vec![Rect::new((0, area.size.h - low).into(), (area.size.w, low).into())]
}

/// Everything one picture of the road needs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scene {
    pub time: f32,
    pub dist: f32,
    pub head: f32,
    pub curve: f32,
    pub speed: f32,
    pub lights: f32,
    pub bass: f32,
    pub level: f32,
    pub pass: f32,
    /// 1: the road without traffic or the car ahead (glyde bench cars=0); 0 on the desktop
    pub no_cars: f32,
    pub net: f32,
    pub rain: f32,
    pub snow: f32,
    pub fog: f32,
    /// local time, 0..24
    pub hour: f32,
    /// the instruments: speed, memory, battery (or the network), as the needles stand
    pub dials: [f32; 3],
    /// is the right one the battery?
    pub battery: bool,
    /// signs beside the road (what's ahead): their nearness, 0 none
    pub signs: [f32; 3],
    /// the last readings, oldest first: CPU, what comes in from the network, memory
    pub hist: [[f32; HIST]; 3],
    /// how far it is to the next reading, 0..1 (the graphs glide along)
    pub shift: f32,
    /// the real time of day, 0..24, for the clock on the dash
    pub clock: f32,
    /// the sound's volume, 0 when muted
    pub vol: f32,
}

/// How many readings the dash's graphs show.
pub const HIST: usize = 16;

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// The sky through the day: (hour, top, at the horizon, how much night).
const SKY: &[(f32, [f32; 3], [f32; 3], f32)] = &[
    (0.0, [0.006, 0.007, 0.018], [0.022, 0.024, 0.048], 1.0),
    (5.0, [0.010, 0.012, 0.032], [0.050, 0.040, 0.075], 1.0),
    (6.8, [0.060, 0.075, 0.160], [0.460, 0.230, 0.180], 0.55),
    (8.2, [0.140, 0.230, 0.400], [0.560, 0.480, 0.430], 0.10),
    (12.0, [0.130, 0.270, 0.480], [0.500, 0.580, 0.640], 0.0),
    (16.0, [0.120, 0.220, 0.400], [0.560, 0.500, 0.440], 0.05),
    (17.8, [0.080, 0.080, 0.190], [0.620, 0.270, 0.130], 0.45),
    (19.2, [0.028, 0.026, 0.078], [0.230, 0.090, 0.130], 0.85),
    (21.0, [0.009, 0.010, 0.026], [0.040, 0.032, 0.062], 1.0),
    (24.0, [0.006, 0.007, 0.018], [0.022, 0.024, 0.048], 1.0),
];

impl Scene {
    fn sky(&self) -> ([f32; 3], [f32; 3], f32) {
        let h = self.hour.clamp(0.0, 23.999);
        let i = SKY.iter().rposition(|s| s.0 <= h).unwrap_or(0).min(SKY.len() - 2);
        let (a, b) = (SKY[i], SKY[i + 1]);
        let t = (h - a.0) / (b.0 - a.0);
        let grey = (self.rain * 0.7 + self.snow * 0.6 + self.fog * 0.5).min(0.85);
        let dull = |c: [f32; 3]| {
            let l = (c[0] + c[1] + c[2]) / 3.0 * 0.85;
            mix3(c, [l, l, l * 1.08], grey)
        };
        (dull(mix3(a.1, b.1, t)), dull(mix3(a.2, b.2, t)), a.3 + (b.3 - a.3) * t)
    }

    /// Sun by day, moon by night: across the sky, low at both ends.
    fn sun(&self) -> (f32, f32) {
        let arc = |from: f32, to: f32| {
            let k = ((self.hour - from).rem_euclid(24.0)) / (to - from).rem_euclid(24.0);
            (0.0..=1.0).contains(&k).then(|| (k * 1.7 - 0.85, (k * std::f32::consts::PI).sin() * 0.86))
        };
        let cloudy = self.rain > 0.2 || self.snow > 0.2 || self.fog > 0.6;
        if cloudy {
            return (0.0, -1.0);
        }
        arc(6.6, 18.2).or_else(|| arc(19.4, 5.4)).unwrap_or((0.0, -1.0))
    }

    /// As `uniforms`, for one kind of picture: 0 the road, 1 the lake, 2 the lake standing still.
    pub fn uniforms_as(&self, accent: [f32; 3], kind: u8) -> Vec<Uniform<'static>> {
        let mut s = *self;
        if kind == 2 {
            (s.time, s.dist, s.pass) = (40.0, 0.0, -1.0);
        }
        let mut u = s.uniforms(accent);
        u.push(Uniform::new("u_mode", kind.min(1) as f32));
        u
    }

    pub fn uniforms(&self, accent: [f32; 3]) -> Vec<Uniform<'static>> {
        let (top, low, night) = self.sky();
        let sun = self.sun();
        vec![
            Uniform::new("u_time", self.time),
            Uniform::new("u_dist", self.dist),
            Uniform::new("u_head", self.head),
            Uniform::new("u_curve", self.curve),
            Uniform::new("u_speed", self.speed),
            Uniform::new("u_lights", self.lights),
            Uniform::new("u_bass", self.bass),
            Uniform::new("u_level", self.level),
            Uniform::new("u_pass", self.pass),
            Uniform::new("u_nocars", self.no_cars),
            Uniform::new("u_net", self.net),
            Uniform::new("u_rain", self.rain),
            Uniform::new("u_snow", self.snow),
            Uniform::new("u_fog", self.fog),
            Uniform::new("u_night", night),
            Uniform::new("u_sun", sun),
            Uniform::new("u_top", (top[0], top[1], top[2])),
            Uniform::new("u_low", (low[0], low[1], low[2])),
            Uniform::new("u_accent", (accent[0], accent[1], accent[2])),
            Uniform::new("u_signs", (self.signs[0], self.signs[1], self.signs[2])),
        ]
    }

    /// Where a sign at nearness `s` stands in a road drawn over `size`: the middle of its
    /// panel and the panel's width, in pixels (as road.glsl places it).
    pub fn sign_spot(&self, s: f32, k: usize, size: (f32, f32)) -> ((f32, f32), f32) {
        const H: f32 = 0.50;
        let (w, h) = size;
        let hs = 0.004 + 0.60 * s;
        let f = 1.0 - s;
        let mid = self.curve * 0.34 * f * f;
        // (the second one stands on the left)
        let side = if k == 1 { -1.0 } else { 1.0 };
        let (px, py) = (mid + side * 1.75 * hs, H + s * (1.0 - H) - hs);
        ((w / 2.0 + px * h, py * h), 1.0 * hs * h)
    }
}

impl Scene {
    /// `lit`: the instruments' light.
    pub fn cabin_uniforms(&self, accent: [f32; 3], height: i32, lit: f32) -> Vec<Uniform<'static>> {
        let (_, low, night) = self.sky();
        let mut u = vec![
            Uniform::new("u_h", height as f32),
            Uniform::new("u_g", (self.dials[0], self.dials[1], self.dials[2])),
            Uniform::new("u_lit", lit),
            Uniform::new("u_lights", self.lights),
            Uniform::new("u_night", night),
            Uniform::new("u_pass", self.pass),
            Uniform::new("u_time", self.time),
            Uniform::new("u_dist", self.dist),
            Uniform::new("u_curve", self.curve),
            Uniform::new("u_low", (low[0], low[1], low[2])),
            Uniform::new("u_accent", (accent[0], accent[1], accent[2])),
            Uniform::new("u_warn", (0.88f32, if self.battery { 0.20f32 } else { -1.0 })),
            Uniform::new("u_level", self.level),
            Uniform::new("u_bass", self.bass),
            Uniform::new("u_flow", self.net),
            Uniform::new("u_vol", self.vol),
            Uniform::new("u_clock", self.clock),
            Uniform::new("u_shift", self.shift),
        ];
        for (k, h) in self.hist.iter().enumerate() {
            for q in 0..4 {
                let v = (h[q * 4], h[q * 4 + 1], h[q * 4 + 2], h[q * 4 + 3]);
                u.push(Uniform::new(HIST_NAMES[k * 4 + q], v));
            }
        }
        u
    }
}

/// The road's shape, as in road.glsl.
const H: f32 = 0.50;
fn middle(curve: f32, s: f32) -> f32 {
    curve * 0.34 * (1.0 - s) * (1.0 - s)
}
fn halfwidth(s: f32) -> f32 {
    0.004 + 0.60 * s
}
/// Posts stand this far apart, in driven distance; every fourth place has a lamp.
const GAP: f32 = 6.0;
const POSTS: i32 = 22;

fn fold(x: f32) -> f32 {
    let x = (x * 0.137).fract();
    ((x * 91.7).sin() * 4375.5).fract().abs()
}

impl Scene {
    /// What stands beside the road, nearest first: blocks and glows in `area`.
    pub fn roadside(&self, area: Rect, accent: [f32; 3]) -> Vec<(Thing, Rect, [f32; 4], f32)> {
        let mut out = Vec::new();
        let (_, _, night) = self.sky();
        let h = area.size.h as f32;
        let w = area.size.w as f32;
        // (x from the middle and y from the top, in heights) → pixels
        let at = |x: f32, y: f32, hw: f32, hh: f32| {
            let l = (area.loc.x as f32 + w / 2.0 + (x - hw) * h).round() as i32;
            let t = (area.loc.y as f32 + (y - hh) * h).round() as i32;
            Rect::new((l, t).into(), (((hw * 2.0 * h).round() as i32).max(1), ((hh * 2.0 * h).round() as i32).max(1)).into())
        };
        let clear = (1.0 - self.fog * 0.75).max(0.1);
        let place = (self.dist / GAP).floor();
        for n in 0..POSTS {
            // along = z * 2.6 + dist, and z = 1 / (s + 0.015)
            let ahead = (n as f32 + 1.0) * GAP - self.dist.rem_euclid(GAP);
            let z = (ahead + 1.2) / 2.6;
            let s = 1.0 / z - 0.015;
            if s <= 0.004 || s > 1.6 {
                continue;
            }
            let id = (place + n as f32 + 1.0).rem_euclid(2400.0 / GAP);
            let y = H + s * (1.0 - H);
            let hw = halfwidth(s);
            let mid = middle(self.curve, s);
            let soft = ((s - 0.004) / 0.03).clamp(0.0, 1.0) * clear;
            let beat = self.bass * (0.6 + 0.4 * (id * 2.4).sin()) + self.level * 0.55 * fold(id + (self.time * 7.0).floor());
            let glow = (0.25 + 0.75 * self.lights) * (0.45 + 1.5 * beat).min(1.6) * soft;
            let lamp_place = id as i32 % 4 == 0;
            for side in [-1.0f32, 1.0] {
                let x = mid + side * 1.24 * hw;
                let tall = 0.15 * s + 0.004;
                let wide = 0.0065 * s + 0.0006;
                let r = 0.016 * s + 0.0016;
                let a = |k: f32| [accent[0] * k, accent[1] * k, accent[2] * k, 0.0];
                // reflector: a hot point in a wide soft glow
                out.push((Thing::Glow, at(x, y - tall * 0.82, r, r), a(1.0), (glow * 0.9).min(1.0)));
                out.push((Thing::Glow, at(x, y - tall * 0.82, r * 4.0, r * 4.0), a(0.45), (glow * 0.35).min(1.0)));
                let ground = if self.rain > 0.1 { 1.4 } else { 0.6 };
                out.push((Thing::Glow, at(x, y, r * 8.0, r * 2.4 * ground), a(0.30), (glow * 0.55).min(1.0)));
                // white posts, lit by the headlights as they come near
                let k = 0.04 + 0.30 * self.lights * s.min(1.0).powf(0.7) + 0.20 * (1.0 - night);
                out.push((Thing::Block, at(x, y - tall / 2.0, wide, tall / 2.0), [k, k, k * 1.05, 1.0], soft));
                // palms beyond the verge, here and there; far ones fade into the haze
                let pick = fold(id * 3.7 + side * 11.0);
                if id as i32 % 2 == 0 && pick > 0.3 {
                    let tall = (4.2 + 1.8 * fold(id * 5.1 + side)) * hw;
                    let px_ = mid + side * (2.3 + 1.0 * pick) * hw;
                    let wide = tall * crate::shapes::PALM.0 as f32 / crate::shapes::PALM.1 as f32;
                    let shade = 0.012 + 0.06 * (1.0 - night);
                    let tint = [shade + 0.5 * shade * (1.0 - night), shade * 1.4, shade * (1.2 + 0.4 * night), 1.0];
                    let shape = ((pick * 7.0) as u8 % 2) * 2 + if side > 0.0 { 0 } else { 1 };
                    let haze = ((s - 0.004) / 0.06).clamp(0.0, 1.0);
                    out.push((Thing::Palm(shape), at(px_, y - tall / 2.0, wide / 2.0, tall / 2.0), tint, haze * clear));
                }
                // a street lamp, over the road on alternating sides
                if lamp_place {
                    let lx = mid + side * 1.50 * hw;
                    let top = 0.98 * s + 0.006;
                    let arm = 0.30 * hw;
                    let hx = lx - side * arm;
                    let on = night * (0.75 + 0.5 * self.bass) * soft * self.lights.max(0.15);
                    let warm = |k: f32| [1.0 * k, 0.80 * k, 0.52 * k, 0.0];
                    let lr = 0.030 * s + 0.0016;
                    out.push((Thing::Glow, at(hx, y - top, lr * 0.8, lr * 0.5), warm(1.0), on.min(1.0)));
                    out.push((Thing::Glow, at(hx, y - top, lr * 6.5, lr * 6.5), warm(0.42), (on * 0.75).min(1.0)));
                    // its pool on the road
                    out.push((Thing::Glow, at(hx, y, 0.62 * hw, 0.085 * s + 0.002), warm(0.20), (on * 0.9).min(1.0)));
                    let k = 0.022 + 0.11 * (1.0 - night);
                    let pole = 0.0062 * s + 0.0005;
                    out.push((Thing::Block, at((hx + lx) / 2.0, y - top, arm / 2.0 + pole, pole * 0.7), [k, k, k, 1.0], soft));
                    out.push((Thing::Block, at(lx, y - top / 2.0, pole, top / 2.0), [k, k, k, 1.0], soft));
                }
            }
        }
        out
    }

    /// The elements of one picture, front to back.
    pub fn elements(
        &self,
        r: &mut GlesRenderer,
        shapes: &mut Shapes,
        shader: &PixelShaderElement,
        area: Rect,
        accent: [f32; 3],
        out: &mut Vec<CockpitElement>,
    ) {
        for (thing, rect, c, a) in self.roadside(area, accent) {
            // things reaching out of the picture are cut there (a small picture in settings)
            let Some(seen) = rect.intersection(area) else { continue };
            if a <= 0.01 {
                continue;
            }
            let buf = match thing {
                Thing::Glow => { let (b, n) = shapes.glow([c[0], c[1], c[2]]); (b, n, n) }
                Thing::Block => { let (b, n) = shapes.block([c[0], c[1], c[2]]); (b, n, n) }
                Thing::Palm(k) => (shapes.palm(k, [c[0], c[1], c[2]]), crate::shapes::PALM.0, crate::shapes::PALM.1),
            };
            // the part of the sprite that is seen
            let (kx, ky) = (buf.1 as f64 / rect.size.w as f64, buf.2 as f64 / rect.size.h as f64);
            let src = Rectangle::new(
                ((seen.loc.x - rect.loc.x) as f64 * kx, (seen.loc.y - rect.loc.y) as f64 * ky).into(),
                (seen.size.w as f64 * kx, seen.size.h as f64 * ky).into(),
            );
            let at = Point::from((seen.loc.x as f64, seen.loc.y as f64));
            if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(r, at, buf.0, Some(a), Some(src), Some(seen.size), Kind::Unspecified) {
                out.push(CockpitElement::Texture(e));
            }
        }
        out.push(CockpitElement::Road(shader.clone()));
    }
}

/// Where the road has turned to, pulled softly back to straight.
fn turned(head: f32, by: f32, dt: f32) -> f32 {
    ((head + by * dt) * (1.0 - 0.004 * dt)).clamp(-14.0, 14.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Thing {
    /// light added to what is behind
    Glow,
    Block,
    /// a palm tree, one of four shapes
    Palm(u8),
}

/// No other car for this long after one.
const QUIET: Duration = Duration::from_secs(25);
/// How long an overtaking car takes.
const PASS: Duration = Duration::from_millis(4200);

/// The drive so far: what the instruments say, smoothed into motion.
pub struct Drive {
    pub scene: Scene,
    last: Option<Instant>,
    started: Instant,
    passing: Option<Instant>,
    /// wanted values; the scene follows them softly
    pub want_speed: f32,
    pub want_net: f32,
    pub test: crate::weather::Sky,
    pub test_hour: Option<f32>,
    pub program: Option<GlesPixelProgram>,
    /// the shader can't run here: the plain "horizon" is shown instead
    pub failed: bool,
    pub elements: Vec<PixelShaderElement>,
    pub cabin: Option<GlesPixelProgram>,
    pub cabin_element: Option<PixelShaderElement>,
    /// where the needles want to be (speed, memory, battery or network)
    pub want_dials: [f32; 3],
    hist: [[f32; HIST]; 3],
    hist_at: Instant,
}

impl Default for Drive {
    fn default() -> Self {
        Self {
            scene: Scene { pass: -1.0, lights: 1.0, hour: 23.0, ..Default::default() },
            last: None,
            started: Instant::now(),
            passing: None,
            want_speed: 0.0,
            want_net: 0.0,
            test: Default::default(),
            test_hour: None,
            program: None,
            failed: false,
            elements: Vec::new(),
            cabin: None,
            cabin_element: None,
            want_dials: [0.0; 3],
            hist: [[0.0; HIST]; 3],
            hist_at: Instant::now(),
        }
    }
}

impl Drive {
    /// A new reading for the dash's graphs: CPU, what comes in, memory (0..1).
    pub fn record(&mut self, now: [f32; 3]) {
        for (h, v) in self.hist.iter_mut().zip(now) {
            h.rotate_left(1);
            h[HIST - 1] = v.clamp(0.0, 1.0);
        }
        self.hist_at = Instant::now();
    }

    /// The processor's readings, the newest last.
    pub fn load(&self) -> [f32; HIST] {
        self.hist[0]
    }

    /// Somebody sent something: a car comes from behind.
    pub fn overtake(&mut self) {
        // a burst of messages is one car
        if self.passing.is_none_or(|p| p.elapsed() > QUIET) {
            self.passing = Some(Instant::now());
        }
    }

    /// Move on to now. `lights`: the headlights (ignition); `sweep`: how much the ignition holds the
    /// needles, and where; `bass`/`level`: the music.
    pub fn step(&mut self, hour: f32, lights: f32, (held, at): (f32, f32), (bass, level): (f32, f32), sky: crate::weather::Sky) {
        let now = Instant::now();
        // after a pause (an app was in front) the drive goes on from where it was
        let dt = self.last.map_or(0.0, |l| (now - l).as_secs_f32()).min(0.1);
        self.last = Some(now);
        let s = &mut self.scene;
        let ease = |v: &mut f32, to: f32, rate: f32| *v += (to - *v) * (1.0 - (-dt * rate).exp());
        ease(&mut s.speed, self.want_speed * lights, 0.7);
        ease(&mut s.net, self.want_net, 1.2);
        ease(&mut s.rain, sky.rain.max(self.test.rain), 0.5);
        ease(&mut s.snow, sky.snow.max(self.test.snow), 0.5);
        ease(&mut s.fog, sky.fog.max(self.test.fog), 0.5);
        let (rb, rl) = (if bass > s.bass { 30.0 } else { 7.0 }, if level > s.level { 24.0 } else { 6.0 });
        ease(&mut s.bass, bass, rb);
        ease(&mut s.level, level, rl);
        s.lights = lights;
        s.hour = self.test_hour.unwrap_or(hour);
        // even at rest the car rolls on
        let v = (2.4 + 10.0 * s.speed) * lights;
        // wraps where the dashes and the posts repeat
        s.dist = (s.dist + v * dt).rem_euclid(2400.0);
        let t = (now - self.started).as_secs_f32();
        s.time = t.rem_euclid(1800.0);
        let way = t * 0.045;
        s.curve = ((way).sin() * 0.6 + (way * 2.3 + 1.0).sin() * 0.4) * lights;
        // (never far from where it began: no wrap, so the moon and the hills don't jump)
        s.head = turned(s.head, s.curve * v * 0.05, dt);
        for (d, want) in s.dials.iter_mut().zip(self.want_dials) {
            let to = want + (at - want) * held;
            // a needle follows quickly while the ignition holds it, else with weight
            let rate = 5.0 + 25.0 * held;
            *d += (to - *d) * (1.0 - (-dt * rate).exp());
        }
        s.hist = self.hist;
        s.shift = (self.hist_at.elapsed().as_secs_f32() / 2.0).min(1.0);
        s.clock = hour;
        s.pass = match self.passing {
            Some(p) if p.elapsed() < PASS => p.elapsed().as_secs_f32() / PASS.as_secs_f32(),
            _ => -1.0,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_moon_never_jumps() {
        let mut head = 0.0f32;
        for i in 0..200_000 {
            let way = i as f32 * 0.016 * 0.045;
            let curve = (way).sin() * 0.6 + (way * 2.3 + 1.0).sin() * 0.4;
            let next = turned(head, curve * 9.8 * 0.05, 0.016);
            assert!((next - head).abs() < 0.02 && next.abs() <= 14.0);
            head = next;
        }
    }
}
