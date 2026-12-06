//! The power button on the dash (and the same words in the drive line): lock, sleep, log out,
//! restart, shut down. The three that close every app ask once more.

use std::{process::Command, time::Duration};

use smithay::reexports::calloop::timer::{TimeoutAction, Timer};

use crate::Desk;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Power {
    Lock,
    Sleep,
    LogOut,
    Restart,
    ShutDown,
}

pub const ALL: [Power; 5] = [Power::Lock, Power::Sleep, Power::LogOut, Power::Restart, Power::ShutDown];

impl Power {
    pub fn label(self) -> &'static str {
        match self {
            Power::Lock => "Lock the screen",
            Power::Sleep => "Sleep",
            Power::LogOut => "Log out",
            Power::Restart => "Restart",
            Power::ShutDown => "Shut down",
        }
    }
    pub fn badge(self) -> &'static str {
        match self {
            Power::Lock => "L",
            Power::Sleep => "Z",
            Power::LogOut => "E",
            Power::Restart => "R",
            Power::ShutDown => "X",
        }
    }
    /// Closes every app: asked once more.
    pub fn closes_apps(self) -> bool {
        !matches!(self, Power::Lock | Power::Sleep)
    }
}

/// The one a line in the drive line means.
pub fn called(q: &str) -> Option<Power> {
    const WORDS: &[(&str, Power)] = &[
        ("lock", Power::Lock),
        ("sleep", Power::Sleep),
        ("suspend", Power::Sleep),
        ("log out", Power::LogOut),
        ("logout", Power::LogOut),
        ("sign out", Power::LogOut),
        ("restart", Power::Restart),
        ("reboot", Power::Restart),
        ("shut down", Power::ShutDown),
        ("shutdown", Power::ShutDown),
        ("power off", Power::ShutDown),
        ("turn off", Power::ShutDown),
    ];
    if q.len() < 3 {
        return None;
    }
    WORDS.iter().find(|(w, _)| w.starts_with(q)).map(|(_, p)| *p)
}

fn systemctl(what: &str) {
    tracing::info!("power: {what}");
    match Command::new("systemctl").arg(what).spawn() {
        Ok(c) => crate::state::reap(c),
        Err(e) => tracing::warn!("power: {e}"),
    }
}

impl Desk {
    pub fn toggle_power(&mut self) {
        let was_open = self.launcher.take().is_some_and(|l| l.power);
        self.needs_redraw = true;
        if was_open {
            return;
        }
        self.switcher = None;
        self.launcher = Some(crate::launcher::Launcher::open_power());
        self.chrome.launcher_at = std::time::Instant::now();
    }

    pub fn power(&mut self, p: Power) {
        // a window in another desktop: that desktop's own buttons do these
        if crate::nested().is_some() && !matches!(p, Power::LogOut) {
            return self.say("Only when Glyde is the session");
        }
        match p {
            Power::Lock => self.lock_screen(),
            Power::Sleep if crate::greeter::on() => systemctl("suspend"),
            Power::Sleep => {
                // locked first, so nobody finds the desktop open on waking; the lock gets a
                // moment to appear
                self.lock_screen();
                let mut tries = 0;
                let _ = self.loop_handle.insert_source(Timer::from_duration(Duration::from_millis(500)), move |_, _, state| {
                    tries += 1;
                    if !(state.lock.on && state.lock.live_surface().is_some()) && tries < 10 {
                        return TimeoutAction::ToDuration(Duration::from_millis(500));
                    }
                    systemctl("suspend");
                    TimeoutAction::Drop
                });
            }
            // what's open is remembered first: leaving closes the apps one by one
            Power::LogOut => {
                self.remember_drive_now();
                self.log_out()
            }
            Power::Restart => {
                self.remember_drive_now();
                systemctl("reboot")
            }
            Power::ShutDown => {
                self.remember_drive_now();
                systemctl("poweroff")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words() {
        assert_eq!(called("shut"), Some(Power::ShutDown));
        assert_eq!(called("log o"), Some(Power::LogOut));
        assert_eq!(called("re"), None);
        assert_eq!(called("shut up"), None);
    }
}
