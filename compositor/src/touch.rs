//! The touchscreen. A finger on the cockpit is a click there, a finger on the settings page can
//! also drag it, and a finger on an app goes to the app as a touch.

use std::collections::HashMap;

use smithay::{
    backend::input::{AbsolutePositionEvent, ButtonState, Event, InputBackend, TouchEvent, TouchSlot},
    input::{
        pointer::{ButtonEvent, MotionEvent as PointerMotion},
        touch::{DownEvent, MotionEvent, UpEvent},
    },
    reexports::wayland_server::Resource,
    utils::{Logical, Point, SERIAL_COUNTER},
};

use crate::Desk;

/// What a finger is doing.
enum Held {
    /// the app has it
    App,
    /// on the settings page: where it began, where it was last, whether it drags
    Page { start: Point<f64, Logical>, at: Point<f64, Logical>, drags: bool },
    /// the line between two apps
    Seam(Point<f64, Logical>),
    /// the cockpit took it, or it only woke the screen
    Nothing,
}

#[derive(Default)]
pub struct Touch {
    held: HashMap<TouchSlot, Held>,
    /// the last thing that moved was a finger: no arrow on the screen
    pub last: bool,
}

/// A finger that moved this far is dragging.
const DRAG: f64 = 12.0;
/// and this much is one notch of the wheel
const NOTCH: f64 = 90.0;

impl Desk {
    fn touch_place<I: InputBackend, E: AbsolutePositionEvent<I>>(&self, e: &E) -> Point<f64, Logical> {
        let size = self.layout.size;
        e.position_transformed((size.w, size.h).into())
    }

    /// `woke`: the screen was off, so this finger only switches it on.
    pub fn touch_down<I: InputBackend>(&mut self, e: I::TouchDownEvent, woke: bool) {
        self.perf.input(e.time_msec());
        let (slot, pos, time) = (e.slot(), self.touch_place(&e), e.time_msec());
        self.touch.last = true;
        self.needs_redraw = true;
        if woke {
            self.touch.held.insert(slot, Held::Nothing);
            return;
        }
        let serial = SERIAL_COUNTER.next_serial();
        let Some(touch) = self.seat.get_touch() else { return };
        if self.lock.on {
            let under = self.lock_surface_under();
            self.touch.held.insert(slot, Held::App);
            touch.down(self, under, &DownEvent { slot, location: pos, serial, time });
            return;
        }
        self.ignition_hurry();
        // the settings page: a tap is a click, a drag scrolls
        let at = pos.to_i32_round();
        let page = self.settings.is_some() && self.launcher.is_none() && self.switcher.is_none();
        if page && !self.layout.dash.contains(at) {
            self.touch.held.insert(slot, Held::Page { start: pos, at: pos, drags: false });
            return;
        }
        let pointer = self.seat.get_pointer().unwrap();
        if pointer.is_grabbed() {
            // a menu is open: a finger outside its app closes it, as a click there would
            let app = self.seat.get_keyboard().and_then(|k| k.current_focus()).and_then(|s| s.client());
            let under = self.surface_under(pos);
            if app.is_none() || under.as_ref().and_then(|(s, _)| s.client()) != app {
                pointer.motion(self, under, &PointerMotion { location: pos, serial, time });
                for state in [ButtonState::Pressed, ButtonState::Released] {
                    let serial = SERIAL_COUNTER.next_serial();
                    pointer.button(self, &ButtonEvent { button: 0x110, state, serial, time });
                }
                pointer.frame(self);
                self.touch.held.insert(slot, Held::Nothing);
                return;
            }
        } else if self.seam.held.is_none() && self.on_seam(at, crate::seam::FINGER) {
            self.seam_take(pos);
            self.touch.held.insert(slot, Held::Seam(pos));
            return;
        } else if self.press(at) {
            self.touch.held.insert(slot, Held::Nothing);
            return;
        }
        let under = self.surface_under(pos);
        self.touch.held.insert(slot, Held::App);
        touch.down(self, under, &DownEvent { slot, location: pos, serial, time });
    }

    pub fn touch_motion<I: InputBackend>(&mut self, e: I::TouchMotionEvent) {
        let (slot, pos, time) = (e.slot(), self.touch_place(&e), e.time_msec());
        match self.touch.held.get_mut(&slot) {
            Some(Held::App) => {
                let under = self.surface_under(pos);
                if let Some(touch) = self.seat.get_touch() {
                    touch.motion(self, under, &MotionEvent { slot, location: pos, time });
                }
            }
            Some(Held::Seam(at)) => {
                *at = pos;
                self.seam_drag(pos);
            }
            Some(Held::Page { start, at, drags }) => {
                let far = pos - *start;
                *drags |= far.x.hypot(far.y) > DRAG;
                if *drags {
                    let by = (at.y - pos.y) / NOTCH;
                    *at = pos;
                    self.settings_scroll(by);
                }
            }
            _ => {}
        }
    }

    pub fn touch_up<I: InputBackend>(&mut self, e: I::TouchUpEvent) {
        let (slot, time) = (e.slot(), e.time_msec());
        match self.touch.held.remove(&slot) {
            Some(Held::App) => {
                if let Some(touch) = self.seat.get_touch() {
                    touch.up(self, &UpEvent { slot, serial: SERIAL_COUNTER.next_serial(), time });
                }
            }
            Some(Held::Seam(at)) => {
                self.seam_release(Some(at));
            }
            Some(Held::Page { start, drags: false, .. }) if self.settings.is_some() => {
                self.settings_click(start.to_i32_round());
            }
            _ => {}
        }
    }

    pub fn touch_cancel(&mut self) {
        self.touch.held.clear();
        self.seam_release(None);
        if let Some(touch) = self.seat.get_touch() {
            touch.cancel(self);
        }
    }

    pub fn touch_frame(&mut self) {
        if let Some(touch) = self.seat.get_touch() {
            touch.frame(self);
        }
    }
}
