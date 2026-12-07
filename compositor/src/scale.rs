//! How large everything is drawn. Glyde lays out in logical units (the screen's pixels divided
//! by the scale) and turns them into pixels only where a frame is built, so text, corners and
//! apps stay sharp at 125 %, 150 % or 200 %.

use smithay::{
    output::Scale as OutputScale,
    utils::{Logical, Physical, Size},
    wayland::compositor::{send_surface_state, with_surface_tree_downward, TraversalAction},
};

use crate::{cockpit::Rect, Desk};

/// The scales Settings offers (the config takes any from 1 to 3, in quarters).
pub const CHOICES: [&str; 5] = ["auto", "1", "1.25", "1.5", "2"];

/// A scale from the config ("1.5", "150%"); None for "auto" or nonsense.
pub fn parse(v: &str) -> Option<f64> {
    let v = v.trim();
    let n: f64 = match v.strip_suffix('%') {
        Some(p) => p.trim().parse::<f64>().ok()? / 100.0,
        None => v.parse().ok()?,
    };
    (1.0..=3.0).contains(&n).then(|| (n * 4.0).round() / 4.0)
}

/// What "auto" means for a screen of `px` pixels that is `mm` millimetres wide (0: not known).
/// Careful on purpose: a scale only when the screen is truly dense, and never so large that less
/// than 900 logical lines are left (Glyde is laid out for at least that). A 1080p laptop stays at 1.
pub fn auto(px: Size<i32, Physical>, mm: (i32, i32)) -> f64 {
    if mm.0 <= 0 || px.w <= 0 || px.h <= 0 {
        return 1.0;
    }
    let dpi = px.w as f64 / (mm.0 as f64 / 25.4);
    // projectors and TVs report silly sizes (or 16:9 "cm" as mm): those stay at 1
    if !(50.0..=600.0).contains(&dpi) {
        return 1.0;
    }
    let s = (dpi / 110.0).min(px.h as f64 / 900.0);
    ((s * 4.0).floor() / 4.0).clamp(1.0, 3.0)
}

/// Logical to pixels for one frame. Rects turn their edges into pixels, so pieces that met still meet.
#[derive(Clone, Copy, Debug)]
pub struct Px(pub f64);

impl Px {
    pub fn n(self, v: i32) -> i32 {
        (v as f64 * self.0).round() as i32
    }
    pub fn f(self, v: f64) -> f64 {
        v * self.0
    }
    /// (the result is in pixels; it keeps the Rect type the drawing code shares)
    pub fn rect(self, r: Rect) -> Rect {
        let (x0, y0) = (self.n(r.loc.x), self.n(r.loc.y));
        let (x1, y1) = (self.n(r.loc.x + r.size.w), self.n(r.loc.y + r.size.h));
        Rect::new((x0, y0).into(), (x1 - x0, y1 - y0).into())
    }
}

impl Desk {
    /// The scale for the screen now: the setting, GLYDE_SCALE (for trying it out), or auto.
    fn wanted_scale(&self) -> f64 {
        if let Some(s) = std::env::var("GLYDE_SCALE").ok().and_then(|v| parse(&v)) {
            return s;
        }
        parse(&self.config.scale).unwrap_or_else(|| auto(self.pixels, self.screen_mm))
    }

    pub fn px(&self) -> Px {
        Px(self.scale)
    }

    /// The leading screen is `pixels` large now (or the scale setting changed): lay everything
    /// out again in logical units, and tell the apps how large to draw.
    pub fn set_screen(&mut self, pixels: Size<i32, Physical>) {
        self.pixels = pixels;
        let s = self.wanted_scale();
        let changed = (s - self.scale).abs() > 1e-6;
        self.scale = s;
        if let Some(output) = &self.output {
            output.change_current_state(None, None, Some(OutputScale::Fractional(s)), None);
        }
        let logical: Size<i32, Logical> =
            (((pixels.w as f64 / s).round() as i32).max(1), ((pixels.h as f64 / s).round() as i32).max(1)).into();
        tracing::info!("screen {}x{} at scale {s}: {}x{}", pixels.w, pixels.h, logical.w, logical.h);
        if changed {
            self.tell_scale_all();
            // pictures made for the old scale are drawn again
            self.wallpaper.texture = None;
        }
        self.relayout(logical);
        self.lock_resize();
        self.needs_redraw = true;
    }

    /// Settings > Display > Size.
    pub fn set_scale(&mut self, v: &str) {
        self.config.scale = v.into();
        self.config.save();
        let pixels = self.pixels;
        self.set_screen(pixels);
        // the pointer stays on the screen
        if let Some(p) = self.seat.get_pointer() {
            let pos = p.current_location();
            let size = self.layout.size;
            let at = (pos.x.clamp(0.0, (size.w - 1) as f64), pos.y.clamp(0.0, (size.h - 1) as f64));
            self.pointer_to(at.into(), 0);
        }
        self.say(&format!("Size: {}", label(v)));
        self.schedule_render();
    }

    /// One surface (and its subsurfaces) learns the scale to draw at.
    pub fn tell_scale(&self, surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface) {
        let s = self.scale;
        let whole = s.ceil() as i32;
        with_surface_tree_downward(
            surface,
            (),
            |_, _, _| TraversalAction::DoChildren(()),
            |surface, states, _| {
                smithay::wayland::fractional_scale::with_fractional_scale(states, |fs| fs.set_preferred_scale(s));
                send_surface_state(surface, states, whole, smithay::utils::Transform::Normal);
            },
            |_, _, _| true,
        );
    }

    fn tell_scale_all(&self) {
        let windows = self.gears.iter().chain(&self.dialogs).chain(&self.newcomers);
        for w in windows {
            if let Some(t) = w.toplevel() {
                self.tell_scale(t.wl_surface());
            }
        }
        if let Some(s) = self.lock.live_surface() {
            self.tell_scale(s);
        }
    }
}

/// How the settings show a choice.
pub fn label(v: &str) -> String {
    match parse(v) {
        Some(s) => format!("{}%", (s * 100.0).round() as i32),
        None => "Automatic".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses() {
        assert_eq!(parse("1.5"), Some(1.5));
        assert_eq!(parse("150%"), Some(1.5));
        assert_eq!(parse("1.3"), Some(1.25));
        assert_eq!(parse("auto"), None);
        assert_eq!(parse("0.5"), None);
        assert_eq!(parse("9"), None);
    }

    #[test]
    fn auto_is_careful() {
        // 14" 1080p laptop: stays at 1
        assert_eq!(auto((1920, 1080).into(), (309, 174)), 1.0);
        // 13" 1080p: 1 too
        assert_eq!(auto((1920, 1080).into(), (294, 165)), 1.0);
        // 14" 2560x1600: 1.75
        assert_eq!(auto((2560, 1600).into(), (301, 188)), 1.75);
        // 15.6" 4K laptop: 2.25
        assert_eq!(auto((3840, 2160).into(), (344, 194)), 2.25);
        // 27" 4K monitor: 1.25
        assert_eq!(auto((3840, 2160).into(), (597, 336)), 1.25);
        // 27" 1440p monitor: 1
        assert_eq!(auto((2560, 1440).into(), (597, 336)), 1.0);
        // size not known (nested, some projectors): 1
        assert_eq!(auto((3840, 2160).into(), (0, 0)), 1.0);
        // a TV saying 16 x 9 mm
        assert_eq!(auto((3840, 2160).into(), (16, 9)), 1.0);
    }
}
