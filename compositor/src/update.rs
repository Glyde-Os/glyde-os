//! The system's own updates (Arch: pacman, and an AUR helper when there is one). Looked for once
//! a day; installed only when the user says so, in a terminal where it can be read and answered.
//! Also notices when a newer Glyde is installed than the one that runs.

use std::{
    path::PathBuf,
    process::Command,
    time::{Duration, Instant, SystemTime},
};

use smithay::reexports::calloop::channel::{self, Event};

use crate::Desk;

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub from: String,
    pub to: String,
}

#[derive(Default)]
pub struct Updates {
    /// None: not looked yet
    pub list: Option<Vec<Item>>,
    pub looking: bool,
    /// why it could not be looked
    pub failed: Option<String>,
    pub looked: Option<Instant>,
    /// the kernel that runs was replaced
    pub restart: bool,
    /// a newer Glyde than this one is installed
    pub newer: bool,
    ticks: u32,
}

/// Glyde's own "updates waiting" note, among the apps' notifications (theirs count up from 1).
pub const UPDATE_NOTE: u32 = u32::MAX - 1;

const DAY: Duration = Duration::from_secs(20 * 3600);

/// "linux 7.3.5 -> 7.3.6"
fn parse(line: &str) -> Option<Item> {
    let mut w = line.split_whitespace();
    let (name, from, arrow, to) = (w.next()?, w.next()?, w.next()?, w.next()?);
    (arrow == "->").then(|| Item { name: name.into(), from: from.into(), to: to.into() })
}

/// Before updating: Glyde's own update source, left off by the installer while it wasn't online,
/// is switched on if it is now (the password asked here is the one the update uses too).
const REPO_ON: &str = "if grep -q '^#\\[glyde\\]$' /etc/pacman.conf && curl -fsI --max-time 10 https://glyde-os.github.io/repo/x86_64/glyde.db >/dev/null 2>&1; then \
    echo \"Glyde's own updates are online: switching them on\"; \
    sudo sed -i '/^#\\[glyde\\]$/,/^#Server = https:\\/\\/glyde-os.github.io/ s/^#//' /etc/pacman.conf; echo; fi\n";

fn helper() -> Option<&'static str> {
    ["yay", "paru"].into_iter().find(|h| crate::state::which(h))
}

fn look() -> Result<Vec<Item>, String> {
    if !crate::state::which("pacman") {
        return Err("Only Arch Linux's updates are known here so far.".into());
    }
    if !crate::state::which("checkupdates") {
        return Err("Install the package pacman-contrib to see what is waiting.".into());
    }
    let out = Command::new("checkupdates").arg("--nocolor").output().map_err(|e| e.to_string())?;
    // 2: nothing to do
    if !out.status.success() && out.status.code() != Some(2) {
        let why = String::from_utf8_lossy(&out.stderr).to_string();
        tracing::info!("checkupdates: {}", why.trim());
        // one repository that can't be reached stops the whole look: say which
        if why.contains("glyde.db") || why.contains("glyde-os.github.io") {
            return Err("Glyde's own update source can't be reached right now, so nothing can be checked. Try again later.".into());
        }
        if why.contains("fakeroot") {
            return Err("Could not look: the package fakeroot is missing (sudo pacman -S fakeroot).".into());
        }
        if why.contains("Could not resolve host") || why.contains("Couldn't resolve host") {
            return Err("Could not look: the computer isn't connected to the internet.".into());
        }
        return Err("Could not look for updates right now. Try again later.".into());
    }
    let mut list: Vec<Item> = String::from_utf8_lossy(&out.stdout).lines().filter_map(parse).collect();
    if let Some(out) = helper().and_then(|h| Command::new(h).args(["-Qua", "--color", "never"]).output().ok()) {
        list.extend(String::from_utf8_lossy(&out.stdout).lines().filter_map(parse));
    }
    Ok(list)
}

/// After these a restart is due.
pub fn deep(name: &str) -> bool {
    matches!(name, "systemd" | "glibc" | "mesa" | "linux-firmware" | "dbus" | "polkit")
        || (name.starts_with("linux") && !name.contains("headers") && !name.contains("docs") && !name.contains("api"))
        || name.starts_with("nvidia")
}

fn kernel_replaced() -> bool {
    let running = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let dir = PathBuf::from("/usr/lib/modules");
    dir.is_dir() && !running.trim().is_empty() && !dir.join(running.trim()).join("kernel").exists()
}

fn stamp() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| crate::state::home().join(".local/state"));
    base.join("glyde/updates-looked")
}

impl Desk {
    /// `quiet`: by itself, once a day; only speaks when there is something.
    pub fn look_for_updates(&mut self, quiet: bool) {
        if std::mem::replace(&mut self.updates.looking, true) {
            return;
        }
        self.needs_redraw = true;
        let (tx, rx) = channel::channel();
        let _ = self.loop_handle.insert_source(rx, move |event, _, state: &mut Desk| {
            let Event::Msg((found, restart)) = event else { return };
            let found: Result<Vec<Item>, String> = found;
            let u = &mut state.updates;
            u.looking = false;
            u.restart = restart;
            u.looked = Some(Instant::now());
            match found {
                Ok(list) => {
                    let n = list.len();
                    u.failed = None;
                    u.list = Some(list);
                    // (and a note already there gets the new count)
                    if n > 0 && (quiet || state.notes.iter().any(|m| m.id == UPDATE_NOTE)) {
                        state.updates_waiting(n);
                    } else if n == 0 {
                        state.notes.retain(|m| m.id != UPDATE_NOTE);
                    }
                }
                Err(e) => u.failed = Some(e),
            }
            state.needs_redraw = true;
        });
        std::thread::spawn(move || {
            let found = look();
            let p = stamp();
            let _ = p.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(p, "");
            let _ = tx.send((found, kernel_replaced()));
        });
    }

    /// Told on the drive line, and kept in the messages (Super+M) until updated: a click on it
    /// opens Settings > Update.
    fn updates_waiting(&mut self, n: usize) {
        let note = crate::notify::Note {
            id: UPDATE_NOTE,
            app: "Glyde".into(),
            summary: format!("{n} update{} waiting", if n == 1 { " is" } else { "s are" }),
            body: "click to see them".into(),
            critical: false,
            default_action: false,
            at: Instant::now(),
        };
        self.note_arrived(note, UPDATE_NOTE);
    }

    /// With every reading of the meters.
    pub fn update_tick(&mut self) {
        let u = &mut self.updates;
        u.ticks += 1;
        if u.ticks % 15 != 0 || crate::nested().is_some() {
            return;
        }
        if !u.newer {
            // (Linux says so when the program's file was replaced)
            u.newer = std::fs::read_link("/proc/self/exe").is_ok_and(|p| p.to_string_lossy().ends_with(" (deleted)"));
            if u.newer {
                tracing::info!("a newer Glyde is installed");
                self.say_for("A new Glyde is installed: log out and in to use it", Duration::from_secs(12), None);
                return;
            }
        }
        let u = &self.updates;
        let due = || match std::fs::metadata(stamp()).and_then(|m| m.modified()) {
            Ok(t) => SystemTime::now().duration_since(t).is_ok_and(|d| d > DAY),
            Err(_) => true,
        };
        if self.config.updates && !u.looking && u.ticks > 100 && self.chrome.net.is_some() && due() {
            self.look_for_updates(true);
        }
    }

    /// In a terminal, where the password is asked and everything can be read.
    /// (Glyde's own update source is switched on here once it's online: the installer leaves it
    /// switched off, as `#[glyde]`, when it couldn't be reached, so Arch's updates still work.)
    pub fn update_now(&mut self) {
        let how = match helper() {
            Some(h) => format!("{h} -Syu"),
            None => PACMAN.into(),
        };
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| "/tmp".into());
        let script = dir.join("glyde-update.sh");
        let text = script_text(&how);
        if let Err(e) = std::fs::write(&script, text) {
            tracing::warn!("update: {e}");
            return self.say("The update could not be started");
        }
        self.close_settings();
        let term = self.terminal_cmd();
        self.spawn_shell(&format!("{term} -e sh '{}'", script.display()));
    }
}

/// What the update's terminal runs. (`how` has quotes of its own: it must not go inside others.)
fn script_text(how: &str) -> String {
    format!(
        "#!/bin/sh\nprintf '\\033]0;Update\\007'\n{REPO_ON}echo 'Updating the system'\necho\n{how}\ncode=$?\nglyde msg updated >/dev/null 2>&1\necho\n\
         [ $code = 0 ] && echo 'Done. Press Enter to close.' || echo 'It did not finish: see above. Press Enter to close.'\nread -r _\n"
    )
}

/// The update without an AUR helper.
const PACMAN: &str = "sudo -p 'Your password, to install them (it does not show while you type): ' pacman -Syu";

#[cfg(test)]
mod tests {
    use super::*;

    /// The shell can read the script, with every way to update.
    #[test]
    fn script() {
        for how in [PACMAN, "paru -Syu"] {
            let out = Command::new("sh").args(["-n", "-c", &script_text(how)]).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        }
    }

    #[test]
    fn lines() {
        let i = parse("linux 7.3.5.arch1-1 -> 7.3.6.arch1-1").unwrap();
        assert_eq!((i.name.as_str(), i.to.as_str()), ("linux", "7.3.6.arch1-1"));
        assert_eq!(parse("linux 7.3.5"), None);
        assert!(deep("linux") && deep("nvidia-utils") && !deep("linux-headers") && !deep("firefox"));
    }
}
