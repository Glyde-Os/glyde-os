//! The seam between two apps side by side: take it with the mouse or a finger and drag it, or
//! Super+Shift+Left / Right. Two quick clicks put it back. Where it was left is remembered.

use std::time::{Duration, Instant};

use smithay::{
    reexports::calloop::timer::{TimeoutAction, Timer},
    utils::{Logical, Point, Rectangle},
};

use crate::{cockpit::SPLIT, Desk};

/// While dragging, the apps are asked to change size at most this often.
const STEP: Duration = Duration::from_millis(30);
/// An app still wider than its seat after this long can't get narrower.
const SETTLE: Duration = Duration::from_millis(800);
/// A key press moves the seam by this much, in percent.
const KEY_STEP: f32 = 5.0;

/// Around the seam, for a mouse and for a finger.
pub const MOUSE: i32 = 2;
pub const FINGER: i32 = 14;

#[derive(Default)]
pub struct Seam {
    /// held: how far from the driver's edge it was taken
    pub held: Option<f64>,
    pub hover: bool,
    moved: Option<Instant>,
    /// the last click on it, for two quick ones
    clicked: Option<Instant>,
    /// only the newest look at the widths counts
    look: std::cell::Cell<u32>,
}

impl Desk {
    /// The gap between the two apps, when it can be taken.
    fn seam(&self) -> Option<Rectangle<i32, Logical>> {
        if self.home || self.settings.is_some() || self.switcher.is_some() || self.launcher.is_some() || self.greeter.is_some() || self.lock.on {
            return None;
        }
        let (driver, pass) = self.layout.seats(self.passenger.is_some());
        let left = driver.loc.x + driver.size.w;
        let p = pass?;
        Some(Rectangle::new((left, driver.loc.y).into(), (p.loc.x - left, driver.size.h).into()))
    }

    pub fn on_seam(&self, pos: Point<i32, Logical>, reach: i32) -> bool {
        let Some(s) = self.seam() else { return false };
        // (a question or dialog lying over it is in front)
        s.loc.x - reach <= pos.x
            && pos.x < s.loc.x + s.size.w + reach
            && s.loc.y <= pos.y
            && pos.y < s.loc.y + s.size.h
            && !self.space.element_under(pos.to_f64()).is_some_and(|(w, _)| self.dialogs.contains(w))
    }

    /// Taken at `pos`. Twice quickly: back to the usual share.
    pub fn seam_take(&mut self, pos: Point<f64, Logical>) {
        let now = Instant::now();
        if self.seam.clicked.take().is_some_and(|t| now - t < Duration::from_millis(400)) {
            self.config.split = SPLIT;
            self.config.save();
            self.seats_again();
            return;
        }
        self.seam.clicked = Some(now);
        let (driver, _) = self.layout.seats(true);
        self.seam.held = Some(pos.x - (driver.loc.x + driver.size.w) as f64);
        self.seam.moved = None;
        self.needs_redraw = true;
    }

    pub fn seam_drag(&mut self, pos: Point<f64, Logical>) {
        let Some(off) = self.seam.held else { return };
        if self.seam().is_none() {
            self.seam.held = None;
            return;
        }
        if self.seam.moved.is_some_and(|t| t.elapsed() < STEP) {
            return;
        }
        self.seam_put(pos.x - off);
    }

    fn seam_put(&mut self, x: f64) {
        let share = self.layout.share((x - self.layout.windshield.loc.x as f64) as i32);
        if share != self.config.split {
            self.seam.moved = Some(Instant::now());
            self.seam.clicked = None;
            self.config.split = share;
            self.seats_again();
        }
    }

    /// Let go: it stays there, and is remembered.
    pub fn seam_release(&mut self, pos: Option<Point<f64, Logical>>) -> bool {
        let Some(off) = self.seam.held.take() else { return false };
        // (a plain click doesn't move it; the last bit of a drag may not have been followed yet)
        if self.seam.moved.take().is_some() {
            if let Some(p) = pos.filter(|_| self.seam().is_some()) {
                self.seam_put(p.x - off);
            }
            self.seam.moved = None;
            self.config.save();
            self.look_at_widths();
        }
        self.needs_redraw = true;
        true
    }

    /// Super+Shift+arrow.
    pub fn seam_nudge(&mut self, by: i32) {
        if self.passenger.is_none() || self.home {
            return;
        }
        let (driver, _) = self.layout.seats(true);
        self.config.split = (self.layout.share(driver.size.w) + by as f32 * KEY_STEP).clamp(20.0, 80.0);
        self.config.save();
        self.seats_again();
    }

    fn seats_again(&mut self) {
        if self.fit_seats() {
            self.configure_all();
            self.place_again();
        }
        self.needs_redraw = true;
    }

    /// Some apps (LibreOffice) never say how narrow they can get: they just stay wider than
    /// asked. Once they had time to follow, look, and give them that much.
    pub fn look_at_widths(&self) {
        let n = self.seam.look.get().wrapping_add(1);
        self.seam.look.set(n);
        let _ = self.loop_handle.insert_source(Timer::from_duration(SETTLE), move |_, _, state: &mut Desk| {
            if state.seam.look.get() == n && state.seam.held.is_none() && state.passenger.is_some() {
                state.note_widths();
                state.seats_again();
            }
            TimeoutAction::Drop
        });
    }
}
