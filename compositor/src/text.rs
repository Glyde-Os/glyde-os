//! Text for the cockpit: one line of text rasterised once into a small buffer, then reused.
//!
//! Two faces: a plain sans for names and reading (Noto Sans or the system's sans-serif)
//! and Orbitron (OFL) for numbers and labels, when installed.

use std::{collections::HashMap, process::Command};

use smithay::{
    backend::{allocator::Fourcc, renderer::element::memory::MemoryRenderBuffer},
    utils::{Logical, Size, Transform},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Face {
    /// names, results, messages
    Ui,
    /// numbers, the clock, small caps labels
    Brand,
}

pub struct Text {
    ui: Option<fontdue::Font>,
    brand: Option<fontdue::Font>,
    cache: HashMap<(String, u32, [u8; 3], Face), (MemoryRenderBuffer, Size<i32, Logical>)>,
}

fn font_file(name: &str) -> Option<String> {
    let out = Command::new("fc-match").args(["-f", "%{file}", name]).output().ok()?;
    let path = String::from_utf8(out.stdout).ok()?;
    (!path.is_empty()).then_some(path)
}

fn load(path: Option<String>) -> Option<fontdue::Font> {
    let p = path?;
    let bytes = std::fs::read(&p).ok()?;
    match fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()) {
        Ok(f) => {
            tracing::info!("font: {p}");
            Some(f)
        }
        Err(e) => {
            tracing::warn!("font {p}: {e}");
            None
        }
    }
}

impl Text {
    pub fn load() -> Self {
        let ui = load(
            std::env::var("GLYDE_FONT")
                .ok()
                .or_else(|| font_file("Noto Sans"))
                .or_else(|| font_file("sans-serif")),
        );
        let brand = load(font_file("Orbitron").filter(|p| p.to_lowercase().contains("orbitron")));
        Self { ui, brand, cache: HashMap::new() }
    }

    fn font(&self, face: Face) -> Option<&fontdue::Font> {
        match face {
            Face::Brand => self.brand.as_ref().or(self.ui.as_ref()),
            Face::Ui => self.ui.as_ref().or(self.brand.as_ref()),
        }
    }

    /// Height of a line at `px`, for layout.
    pub fn line_height(&self, px: f32, face: Face) -> i32 {
        self.font(face)
            .and_then(|f| f.horizontal_line_metrics(px))
            .map(|m| (m.ascent - m.descent).ceil() as i32)
            .unwrap_or(px as i32)
    }

    /// Width the text would take, without drawing it.
    pub fn width(&self, s: &str, px: f32, face: Face) -> i32 {
        let Some(font) = self.font(face) else { return 0 };
        s.chars().map(|c| font.metrics(c, px).advance_width).sum::<f32>().ceil() as i32
    }

    /// A buffer with the text drawn in `rgb` on transparent, and its size.
    pub fn get(&mut self, s: &str, px: f32, rgb: [f32; 3], face: Face) -> Option<(&MemoryRenderBuffer, Size<i32, Logical>)> {
        if s.is_empty() {
            return None;
        }
        let col = rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8);
        let key = (s.to_string(), (px * 4.0) as u32, col, face);
        if self.cache.len() > 400 {
            self.cache.clear();
        }
        if !self.cache.contains_key(&key) {
            let font = self.font(face)?;
            let lm = font.horizontal_line_metrics(px)?;
            let w = self.width(s, px, face).max(1);
            let h = (lm.ascent - lm.descent).ceil() as i32;
            let baseline = lm.ascent.round() as i32;
            // Argb8888 is B,G,R,A in memory; premultiplied
            let mut data = vec![0u8; (w * h * 4) as usize];
            let mut pen = 0.0f32;
            for c in s.chars() {
                let (m, bitmap) = font.rasterize(c, px);
                let gx = (pen + m.xmin as f32).round() as i32;
                let gy = baseline - m.height as i32 - m.ymin;
                for row in 0..m.height as i32 {
                    for colx in 0..m.width as i32 {
                        let (x, y) = (gx + colx, gy + row);
                        if x < 0 || y < 0 || x >= w || y >= h {
                            continue;
                        }
                        let a = bitmap[(row * m.width as i32 + colx) as usize] as u32;
                        let i = ((y * w + x) * 4) as usize;
                        if a <= data[i + 3] as u32 {
                            continue;
                        }
                        data[i] = (col[2] as u32 * a / 255) as u8;
                        data[i + 1] = (col[1] as u32 * a / 255) as u8;
                        data[i + 2] = (col[0] as u32 * a / 255) as u8;
                        data[i + 3] = a as u8;
                    }
                }
                pen += m.advance_width;
            }
            let buf = MemoryRenderBuffer::from_slice(&data, Fourcc::Argb8888, (w, h), 1, Transform::Normal, None);
            self.cache.insert(key.clone(), (buf, (w, h).into()));
        }
        self.cache.get(&key).map(|(b, s)| (b, *s))
    }
}
