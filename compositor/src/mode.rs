//! The power mode (power saver, balanced, performance): a click on the battery on the dash
//! chooses it. power-profiles-daemon keeps it; an active user may switch it without a password.

use std::process::Command;

use crate::Desk;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Saver,
    Balanced,
    Performance,
}

pub const ALL: [Mode; 3] = [Mode::Saver, Mode::Balanced, Mode::Performance];

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::Saver => "Power saver",
            Mode::Balanced => "Balanced",
            Mode::Performance => "Performance",
        }
    }
    pub fn about(self) -> &'static str {
        match self {
            Mode::Saver => "the battery lasts longest",
            Mode::Balanced => "for every day",
            Mode::Performance => "fastest, uses more battery",
        }
    }
    pub fn badge(self) -> &'static str {
        match self {
            Mode::Saver => "S",
            Mode::Balanced => "B",
            Mode::Performance => "P",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Mode::Saver => "power-saver",
            Mode::Balanced => "balanced",
            Mode::Performance => "performance",
        }
    }
    fn from_name(s: &str) -> Option<Mode> {
        ALL.into_iter().find(|m| m.name() == s)
    }
}

/// "power mode", "power saver", "performance"... typed in the drive line.
pub fn called(q: &str) -> bool {
    const WORDS: &[&str] = &["power mode", "power saver", "power saving", "battery saver", "performance", "balanced", "energy"];
    let q = q.trim();
    q.len() >= 4 && WORDS.iter().any(|w| w.starts_with(q) || q.starts_with(w))
}

/// The daemon's newer name first, then the old one (both are answered by today's daemon).
const BUSES: [(&str, &str, &str); 2] = [
    ("org.freedesktop.UPower.PowerProfiles", "/org/freedesktop/UPower/PowerProfiles", "org.freedesktop.UPower.PowerProfiles"),
    ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles", "net.hadess.PowerProfiles"),
];

fn get(prop: &str) -> Option<(usize, String)> {
    BUSES.iter().enumerate().find_map(|(i, (dest, path, iface))| {
        let out = Command::new("busctl").args(["--system", "get-property", dest, path, iface, prop]).output().ok()?;
        out.status.success().then(|| (i, String::from_utf8_lossy(&out.stdout).into_owned()))
    })
}

/// The modes this PC has, and the one that is on; None: no power-profiles-daemon.
pub fn now() -> Option<(Vec<Mode>, Option<Mode>)> {
    let (_, active) = get("ActiveProfile")?;
    let (_, profiles) = get("Profiles")?;
    Some(parse(&profiles, &active))
}

/// busctl's answers: `aa{sv} 3 4 "Profile" s "power-saver" ...` and `s "balanced"`.
fn parse(profiles: &str, active: &str) -> (Vec<Mode>, Option<Mode>) {
    let quoted: Vec<&str> = profiles.split('"').skip(1).step_by(2).collect();
    let mut have: Vec<Mode> = quoted.windows(2).filter(|w| w[0] == "Profile").filter_map(|w| Mode::from_name(w[1])).collect();
    have.sort_by_key(|m| ALL.iter().position(|a| a == m));
    have.dedup();
    let on = active.split('"').nth(1).and_then(Mode::from_name);
    (have, on)
}

fn set(m: Mode) -> bool {
    let Some((i, _)) = get("ActiveProfile") else { return false };
    let (dest, path, iface) = BUSES[i];
    match Command::new("busctl").args(["--system", "set-property", dest, path, iface, "ActiveProfile", "s", m.name()]).spawn() {
        Ok(c) => {
            crate::state::reap(c);
            true
        }
        Err(e) => {
            tracing::warn!("power mode: {e}");
            false
        }
    }
}

impl Desk {
    /// The battery on the dash: the power modes, or (without them) what the battery says.
    pub fn toggle_modes(&mut self) -> bool {
        let was_open = self.launcher.take().is_some_and(|l| l.modes.is_some());
        self.needs_redraw = true;
        if was_open {
            return true;
        }
        // nested, the modes are the outer desktop's business
        let Some((have, on)) = crate::nested().is_none().then(now).flatten().filter(|(h, _)| h.len() > 1) else { return false };
        self.switcher = None;
        let battery = if self.chrome.bat.is_some() { self.battery_line() } else { String::new() };
        self.launcher = Some(crate::launcher::Launcher::open_modes(have, on, battery));
        self.chrome.launcher_at = std::time::Instant::now();
        true
    }

    pub fn mode_chosen(&mut self, m: Mode) {
        if set(m) {
            self.say(&format!("Power mode: {}", m.label().to_lowercase()));
        } else {
            self.say("The power mode can't be changed here");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_busctl() {
        let p = r#"aa{sv} 3 4 "Profile" s "power-saver" "CpuDriver" s "intel_pstate" "PlatformDriver" s "placeholder" "Driver" s "multiple" 4 "Profile" s "balanced" "CpuDriver" s "intel_pstate" 3 "Profile" s "performance" "Driver" s "intel_pstate""#;
        assert_eq!(parse(p, r#"s "balanced""#), (ALL.to_vec(), Some(Mode::Balanced)));
        // a PC without performance
        let p = r#"aa{sv} 2 2 "Profile" s "balanced" "Driver" s "placeholder" 2 "Profile" s "power-saver" "Driver" s "placeholder""#;
        assert_eq!(parse(p, r#"s "power-saver""#), (vec![Mode::Saver, Mode::Balanced], Some(Mode::Saver)));
        assert_eq!(parse("", ""), (vec![], None));
    }

    #[test]
    fn words() {
        assert!(called("power m") && called("perf") && called("power saver") && called("balanced"));
        assert!(!called("pow") && !called("power off") && !called("shut down") && !called("perl"));
    }
}
