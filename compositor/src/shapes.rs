//! Rounded corners, cheaply: a rounded rectangle is three plain blocks plus four small
//! quarter-disc textures. "Caps" are the opposite (the corner outside the arc), laid over an
//! app or a picture to round its corners. Only the r×r corner pieces are ever stored.

use std::collections::HashMap;

use smithay::{
    backend::{allocator::Fourcc, renderer::element::memory::MemoryRenderBuffer},
    utils::Transform,
};

/// Top-left, top-right, bottom-left, bottom-right.
pub const CORNERS: [(bool, bool); 4] = [(false, false), (true, false), (false, true), (true, true)];

#[derive(Default)]
pub struct Shapes {
    cache: HashMap<(i32, usize, [u8; 4], bool), MemoryRenderBuffer>,
    cursor: Option<(u32, MemoryRenderBuffer)>,
    sprites: HashMap<(bool, [u8; 3]), MemoryRenderBuffer>,
    palms: HashMap<(u8, [u8; 3]), MemoryRenderBuffer>,
}

/// A palm's picture, in pixels.
pub const PALM: (i32, i32) = (200, 320);

const GLOW: i32 = 64;

/// The pointer: a plain arrow, light with a dark edge, tip at (0, 0).
const ARROW: [(f32, f32); 7] = [(0.0, 0.0), (0.0, 17.0), (4.2, 13.2), (7.2, 19.8), (9.6, 18.8), (6.6, 12.2), (12.0, 12.2)];

fn inside(p: (f32, f32), poly: &[(f32, f32)]) -> bool {
    let mut c = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            c = !c;
        }
        j = i;
    }
    c
}

impl Shapes {
    /// The pointer, drawn at `scale` times its size.
    pub fn cursor(&mut self, scale: f64) -> &MemoryRenderBuffer {
        let k = scale.clamp(1.0, 3.0) as f32;
        let key = (k * 4.0).round() as u32;
        if self.cursor.as_ref().is_some_and(|(at, _)| *at != key) {
            self.cursor = None;
        }
        &self.cursor.get_or_insert_with(|| {
            let (w, h) = ((16.0 * k).ceil() as i32, (23.0 * k).ceil() as i32);
            let arrow: Vec<(f32, f32)> = ARROW.iter().map(|(x, y)| (x * k, y * k)).collect();
            let grow: Vec<(f32, f32)> = ARROW.iter().map(|(x, y)| ((x * 1.12 + 0.4) * k, (y * 1.08 + 0.4) * k)).collect();
            let mut data = vec![0u8; (w * h * 4) as usize];
            for y in 0..h {
                for x in 0..w {
                    // 4x4 samples per pixel: fill inside the arrow, edge in the band around it
                    let (mut fill, mut edge) = (0.0f32, 0.0f32);
                    for sy in 0..4 {
                        for sx in 0..4 {
                            let p = (x as f32 + (sx as f32 + 0.5) / 4.0 - k, y as f32 + (sy as f32 + 0.5) / 4.0 - k);
                            if inside(p, &arrow) {
                                fill += 1.0 / 16.0;
                            } else if inside(p, &grow) {
                                edge += 1.0 / 16.0;
                            }
                        }
                    }
                    let a = fill + edge;
                    let v = if a > 0.0 { (fill * 0.94 + edge * 0.05) / a } else { 0.0 };
                    let i = ((y * w + x) * 4) as usize;
                    let c = (v * a * 255.0) as u8;
                    data[i] = c;
                    data[i + 1] = c;
                    data[i + 2] = c;
                    data[i + 3] = (a * 255.0) as u8;
                }
            }
            (key, MemoryRenderBuffer::from_slice(&data, Fourcc::Argb8888, (w, h), 1, Transform::Normal, None))
        })
        .1
    }

    /// Light: a soft disc that adds to what is behind it (colour without cover). And its side.
    pub fn glow(&mut self, rgb: [f32; 3]) -> (&MemoryRenderBuffer, i32) {
        let buf = self.sprite(true, rgb, GLOW, |x, y| {
            let (x, y) = (x as f32 + 0.5 - 32.0, y as f32 + 0.5 - 32.0);
            let d = ((x * x + y * y).sqrt() / 32.0).min(1.0);
            let f = (1.0 - d * d).powi(2);
            (f * f * 0.75 + (-(d * 7.0).powi(2)).exp() * 0.25, false)
        });
        (buf, GLOW)
    }

    /// A palm tree's silhouette in `rgb`, one of four shapes (odd ones lean the other way):
    /// a curved trunk and drooping fronds with their leaflets. Drawn once, then only placed.
    pub fn palm(&mut self, shape: u8, rgb: [f32; 3]) -> &MemoryRenderBuffer {
        let col = rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        if self.palms.len() > 32 {
            self.palms.clear();
        }
        self.palms.entry((shape, col)).or_insert_with(|| {
            let (w, h) = PALM;
            let mut cover = vec![0f32; (w * h) as usize];
            let rnd = |i: u32| {
                let mut x = (i + shape as u32 * 977).wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
                x ^= x >> 15;
                x = x.wrapping_mul(0x2C1B_3C6D);
                x ^= x >> 12;
                (x & 0xFFFF) as f32 / 65535.0
            };
            let flip = if shape % 2 == 1 { -1.0 } else { 1.0 };
            // the trunk: from the foot up to the crown, bending
            let lean = (12.0 + 26.0 * rnd(1)) * flip;
            let top = (w as f32 / 2.0 + lean, 78.0 + 18.0 * rnd(2));
            let trunk = |t: f32| (w as f32 / 2.0 + lean * t * t, h as f32 - 1.0 - (h as f32 - 1.0 - top.1) * t);
            let mut strokes: Vec<((f32, f32), f32)> = Vec::new();
            for i in 0..=60 {
                let t = i as f32 / 60.0;
                strokes.push((trunk(t), 5.5 - 2.5 * t));
            }
            // the fronds: out from the crown, drooping, with leaflets along them
            let n = 8;
            for f in 0..n {
                let a = f as f32 / n as f32 * std::f32::consts::TAU + rnd(10 + f) * 0.5;
                let len = 62.0 + 30.0 * rnd(20 + f);
                let (dx, dy) = (a.cos(), a.sin() * 0.45 - 0.35);
                let droop = 0.9 + 0.6 * rnd(30 + f);
                let pt = |t: f32| (top.0 + dx * len * t, top.1 + dy * len * t + droop * len * t * t * 0.55);
                for i in 0..=40 {
                    let t = i as f32 / 40.0;
                    let (x, y) = pt(t);
                    strokes.push(((x, y), 2.2 * (1.0 - t) + 0.6));
                    // leaflets: short strokes either side, pointing out and down
                    if i % 3 == 0 && t > 0.08 && t < 0.97 {
                        let leaf = 15.0 * (std::f32::consts::PI * t).sin() * (0.8 + 0.4 * rnd(100 + f * 50 + i));
                        let (nx, ny) = (pt(t + 0.02).0 - x, pt(t + 0.02).1 - y);
                        let l = (nx * nx + ny * ny).sqrt().max(0.001);
                        let (px_, py_) = (-ny / l, nx / l);
                        for sgn in [-1.0f32, 1.0] {
                            for k in 1..=6 {
                                let u = k as f32 / 6.0;
                                let lx = x + (px_ * sgn * 0.8 + nx / l * 0.5) * leaf * u;
                                let ly = y + (py_ * sgn * 0.8 + ny / l * 0.5) * leaf * u + 4.0 * u * u;
                                strokes.push(((lx, ly), 1.1 * (1.0 - u) + 0.4));
                            }
                        }
                    }
                }
            }
            for ((sx, sy), r) in strokes {
                let (x0, x1) = (((sx - r - 1.5).floor() as i32).max(0), ((sx + r + 1.5).ceil() as i32).min(w - 1));
                let (y0, y1) = (((sy - r - 1.5).floor() as i32).max(0), ((sy + r + 1.5).ceil() as i32).min(h - 1));
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let d = ((x as f32 + 0.5 - sx).powi(2) + (y as f32 + 0.5 - sy).powi(2)).sqrt();
                        let c = (r + 0.5 - d).clamp(0.0, 1.0);
                        let i = (y * w + x) as usize;
                        cover[i] = cover[i].max(c);
                    }
                }
            }
            let mut data = vec![0u8; (w * h * 4) as usize];
            for (i, c) in cover.iter().enumerate() {
                let a = (c * 255.0).round() as u8;
                data[i * 4] = (col[2] as f32 * c) as u8;
                data[i * 4 + 1] = (col[1] as f32 * c) as u8;
                data[i * 4 + 2] = (col[0] as f32 * c) as u8;
                data[i * 4 + 3] = a;
            }
            MemoryRenderBuffer::from_slice(&data, Fourcc::Argb8888, (w, h), 1, Transform::Normal, None)
        })
    }

    /// A plain block of colour, to be stretched.
    pub fn block(&mut self, rgb: [f32; 3]) -> (&MemoryRenderBuffer, i32) {
        (self.sprite(false, rgb, 4, |_, _| (1.0, true)), 4)
    }

    fn sprite(&mut self, light: bool, rgb: [f32; 3], n: i32, f: impl Fn(i32, i32) -> (f32, bool)) -> &MemoryRenderBuffer {
        let col = rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        // slowly changing colours (dusk) must not pile up
        if self.sprites.len() > 48 {
            self.sprites.clear();
        }
        self.sprites.entry((light, col)).or_insert_with(|| {
            let mut data = vec![0u8; (n * n * 4) as usize];
            for y in 0..n {
                for x in 0..n {
                    let (k, cover) = f(x, y);
                    let i = ((y * n + x) * 4) as usize;
                    for (j, c) in [col[2], col[1], col[0]].into_iter().enumerate() {
                        data[i + j] = (c as f32 * k) as u8;
                    }
                    data[i + 3] = if cover { 255 } else { 0 };
                }
            }
            MemoryRenderBuffer::from_slice(&data, Fourcc::Argb8888, (n, n), 1, Transform::Normal, None)
        })
    }

    /// An r×r corner piece. `outside`: fill outside the arc (a cap) instead of inside (a disc).
    pub fn corner(&mut self, r: i32, corner: usize, rgba: [f32; 4], outside: bool) -> &MemoryRenderBuffer {
        let col = rgba.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        let key = (r, corner, col, outside);
        if self.cache.len() > 200 {
            self.cache.clear();
        }
        self.cache.entry(key).or_insert_with(|| {
            let (flip_x, flip_y) = CORNERS[corner];
            let n = r.max(1);
            let mut data = vec![0u8; (n * n * 4) as usize];
            for y in 0..n {
                for x in 0..n {
                    // distance from the arc's centre, which sits at the inner corner of the piece
                    let px = if flip_x { x as f32 + 0.5 } else { n as f32 - x as f32 - 0.5 };
                    let py = if flip_y { y as f32 + 0.5 } else { n as f32 - y as f32 - 0.5 };
                    let d = (px * px + py * py).sqrt() - n as f32;
                    let inside = (0.5 - d).clamp(0.0, 1.0);
                    let cover = if outside { 1.0 - inside } else { inside };
                    let a = cover * col[3] as f32 / 255.0;
                    let i = ((y * n + x) * 4) as usize;
                    // Argb8888: B, G, R, A in memory, premultiplied
                    data[i] = (col[2] as f32 * a) as u8;
                    data[i + 1] = (col[1] as f32 * a) as u8;
                    data[i + 2] = (col[0] as f32 * a) as u8;
                    data[i + 3] = (a * 255.0) as u8;
                }
            }
            MemoryRenderBuffer::from_slice(&data, Fourcc::Argb8888, (n, n), 1, Transform::Normal, None)
        })
    }
}
