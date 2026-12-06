//! Ignition and engine off: logging in starts the car (the dash wakes, the needles sweep, the
//! road lights up and AXEL says hello), unlocking is a short start, locking and logging out
//! switch it off. All of it can be switched off in settings.

use std::time::{Duration, Instant};

use smithay::reexports::calloop::timer::{TimeoutAction, Timer};

use crate::Desk;

/// The whole start plays this much slower than it is written below.
const PACE: f32 = 0.76;
const START: Duration = Duration::from_millis(4750);
/// After the first picture is on the screen the panel may still be dark from switching over.
const SETTLE: Duration = Duration::from_millis(900);
/// No screen that tells: start anyway.
const NO_SCREEN: Duration = Duration::from_secs(4);
const SHORT: Duration = Duration::from_millis(1300);
const SOFT: Duration = Duration::from_millis(1700);
pub const OFF: Duration = Duration::from_millis(650);
/// Engine off for a lock that never came: the desktop comes back.
const OFF_HOLD: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Ignition {
    start: Option<(Instant, bool)>,
    off: Option<Instant>,
    /// the session begins: dark until the screen shows our first picture
    waiting: bool,
    seen: bool,
    /// logged in from Glyde's login screen: the car was running there, so it only comes out of the dark
    soft: bool,
}

/// What the start does to the picture at this moment.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// black over the road, 0..1
    pub dark: f32,
    /// switched off: black over everything, the apps too, 0..1
    pub cover: f32,
    /// the instruments: how far they are from the truth (1: shown at `needle`), and where
    pub override_by: f32,
    pub needle: f32,
    /// the dash's letters and lamps
    pub dash: f32,
    pub lights: f32,
}

const DRIVING: Look = Look { dark: 0.0, cover: 0.0, override_by: 0.0, needle: 0.0, dash: 1.0, lights: 1.0 };

fn ramp(t: f32, from: f32, to: f32) -> f32 {
    let k = ((t - from) / (to - from)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// The start, `t` seconds in.
fn starting(t: f32, short: bool) -> Look {
    if short {
        let needle = ramp(t, 0.05, 0.45) - ramp(t, 0.55, 1.1);
        return Look { override_by: 1.0 - ramp(t, 0.6, 1.2), needle: needle.max(0.0), dark: 0.0, cover: 0.0, dash: 1.0, lights: ramp(t, 0.0, 0.6) };
    }
    // the headlights catch, fail, and stay
    let flicker = match t {
        t if t < 1.25 => 0.0,
        t if t < 1.33 => 0.75,
        t if t < 1.45 => 0.10,
        t if t < 1.52 => 0.9,
        t if t < 1.60 => 0.35,
        _ => 0.35 + 0.65 * ramp(t, 1.60, 2.4),
    };
    Look {
        cover: 0.0,
        dark: (1.0 - ramp(t, 1.15, 2.9)).min(1.0 - 0.45 * flicker),
        override_by: 1.0 - ramp(t, 1.9, 2.7),
        needle: (ramp(t, 0.45, 1.25) - ramp(t, 1.45, 2.3)).max(0.0),
        dash: ramp(t, 0.15, 0.7),
        lights: flicker,
    }
}

/// After the login screen: out of the dark, the dash waking, the needles one sweep.
fn arriving(t: f32) -> Look {
    let needle = (ramp(t, 0.3, 0.75) - ramp(t, 0.85, 1.5)).max(0.0);
    Look { cover: 0.0, dark: 1.0 - ramp(t, 0.05, 1.1), override_by: 1.0 - ramp(t, 0.9, 1.6), needle, dash: ramp(t, 0.0, 0.6), lights: ramp(t, 0.1, 0.9) }
}

impl Ignition {
    pub fn look(&self) -> Look {
        if let Some(off) = self.off {
            let t = off.elapsed();
            if t < OFF_HOLD {
                let k = ramp(t.as_secs_f32(), 0.0, OFF.as_secs_f32());
                return Look { dark: 0.0, cover: k, override_by: k, needle: 0.0, dash: 1.0 - 0.75 * k, lights: 1.0 - k };
            }
        }
        if self.waiting {
            return starting(0.0, false);
        }
        match self.start {
            Some((at, true)) if at.elapsed() < SHORT => starting(at.elapsed().as_secs_f32(), true),
            Some((at, false)) if self.soft && at.elapsed() < SOFT => arriving(at.elapsed().as_secs_f32()),
            Some((_, false)) if self.soft => DRIVING,
            Some((at, false)) if at.elapsed() < START => starting(at.elapsed().as_secs_f32() * PACE, false),
            _ => DRIVING,
        }
    }

    pub fn running(&self) -> bool {
        self.off.is_some_and(|t| t.elapsed() < OFF + Duration::from_millis(100))
            || self.start.is_some_and(|(t, short)| t.elapsed() < if short { SHORT } else { START } + Duration::from_millis(100))
            // (drawn until the screen has taken a picture)
            || self.waiting
    }
}

impl Desk {
    /// The session begins: the start waits for a screen that shows it.
    pub fn ignition_begin(&mut self) {
        if !self.config.ignition {
            return;
        }
        self.ignition.waiting = true;
        if std::env::var_os("GLYDE_FROM_GREETER").is_some() {
            self.ignition.soft = true;
            std::env::remove_var("GLYDE_FROM_GREETER");
        }
        self.chrome.show_cabin(NO_SCREEN + START, true);
        self.needs_redraw = true;
        let _ = self.loop_handle.insert_source(Timer::from_duration(NO_SCREEN), |_, _, state| {
            if std::mem::take(&mut state.ignition.waiting) {
                state.ignition_start(false);
            }
            TimeoutAction::Drop
        });
    }

    /// The screen took a picture.
    pub fn ignition_screen(&mut self) {
        if !self.ignition.waiting || self.ignition.seen {
            return;
        }
        self.ignition.seen = true;
        let _ = self.loop_handle.insert_source(Timer::from_duration(SETTLE), |_, _, state| {
            if std::mem::take(&mut state.ignition.waiting) {
                tracing::info!("ignition");
                state.ignition_start(false);
            }
            TimeoutAction::Drop
        });
    }

    pub fn ignition_start(&mut self, short: bool) {
        self.ignition.off = None;
        if !self.config.ignition {
            return;
        }
        self.ignition.start = Some((Instant::now(), short));
        // the greeting is read, then the car sinks away from the view (unlocking doesn't bring it)
        if !short {
            self.chrome.cabin_until = Instant::now();
            self.chrome.show_cabin(START + Duration::from_millis(4000), true);
        }
        self.chrome.sweep();
        self.needs_redraw = true;
        if !short && !crate::greeter::on() {
            let wait = if self.ignition.soft { 1500 } else { 3500 };
            let _ = self.loop_handle.insert_source(Timer::from_duration(Duration::from_millis(wait)), |_, _, state| {
                let hello = state.greeting();
                state.say_for(&hello, Duration::from_secs(7), None);
                TimeoutAction::Drop
            });
        }
    }

    /// A key or a click: whoever is in a hurry doesn't wait for the rest of the start.
    pub fn ignition_hurry(&mut self) {
        let Some((at, false)) = self.ignition.start else { return };
        let end = Duration::from_secs_f32(2.6 / PACE);
        let since = at.elapsed();
        // (the key that logged in may still be coming up)
        if since < Duration::from_millis(250) || since > end {
            return;
        }
        if let Some(t) = Instant::now().checked_sub(end) {
            self.ignition.start = Some((t, false));
        }
        self.chrome.cabin_until = Instant::now() + Duration::from_millis(1500);
        self.needs_redraw = true;
    }

    pub fn ignition_off(&mut self) {
        if !self.config.ignition {
            return;
        }
        self.ignition.off = Some(Instant::now());
        self.needs_redraw = true;
        let _ = self.loop_handle.insert_source(Timer::from_duration(OFF_HOLD + Duration::from_millis(50)), |_, _, state| {
            if state.ignition.off.is_some_and(|t| t.elapsed() >= OFF_HOLD) {
                state.ignition.off = None;
            }
            state.needs_redraw = true;
            TimeoutAction::Drop
        });
    }

    /// The engine is off (or it isn't wanted): leave.
    pub fn log_out(&mut self) {
        if !self.config.ignition {
            self.running = false;
            return;
        }
        self.launcher = None;
        self.ignition_off();
        let _ = self.loop_handle.insert_source(Timer::from_duration(OFF), |_, _, state| {
            state.running = false;
            TimeoutAction::Drop
        });
    }

    fn greeting(&self) -> String {
        let hour = crate::gauges::hour();
        let part = match hour as u32 {
            5..=10 => "Good morning",
            11..=16 => "Good afternoon",
            17..=21 => "Good evening",
            _ => "Late one tonight",
        };
        let name = Self::driver_name();
        let name = {
            let mut c = name.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        };
        let mut s = if name.is_empty() { format!("{part}.") } else { format!("{part}, {name}.") };
        if let Some(b) = self.chrome.bat {
            let b = (b * 100.0).round() as i32;
            match (self.chrome.on_battery, b) {
                (true, ..=25) => s.push_str(&format!(" Battery at {b}%: charge soon.")),
                (true, _) => s.push_str(&format!(" Battery {b}%.")),
                _ => {}
            }
        }
        if self.chrome.net.is_none() {
            s.push_str(" No network yet.");
        }
        s.push_str(" The road is yours.");
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_dark_and_ends_driving() {
        let a = starting(0.0, false);
        assert!(a.dark > 0.99 && a.lights == 0.0 && a.dash == 0.0);
        let b = starting(3.5, false);
        assert!(b.dark < 0.01 && b.lights > 0.99 && b.override_by < 0.01);
        let c = starting(1.25, true);
        assert!(c.override_by < 0.01 && c.lights > 0.99);
    }
}
