//! The user's own keys: Mod and a letter start a program, or go to it when it is open already.
//! "bind e nautilus" (or "bind t notes", an app's name) in the drive line adds one, "bind e off" takes it away.

use crate::Desk;

/// Letters that Glyde itself uses.
pub const TAKEN: &str = "acdfhklmnopqw";

/// What new users get; those whose program isn't installed are not shown and do nothing.
pub fn defaults() -> Vec<(char, String)> {
    // files: Glyde's own when it's installed (tools/install.sh puts it there)
    let files = if crate::state::which("glyde-files") { "glyde-files" } else { "nautilus" };
    let browser = if crate::state::which("glyde-browser") { "glyde-browser" } else { "firefox" };
    [('b', browser), ('e', files), ('z', "brave-origin")].map(|(k, c)| (k, c.to_string())).into()
}

/// "B firefox" as it stands in the settings file.
pub fn parse(s: &str) -> Option<(char, String)> {
    let (k, cmd) = s.trim().split_once(char::is_whitespace)?;
    let mut k = k.chars();
    let c = k.next()?.to_ascii_lowercase();
    let cmd = cmd.trim();
    (k.next().is_none() && c.is_ascii_lowercase() && !TAKEN.contains(c) && !cmd.is_empty()).then(|| (c, cmd.to_string()))
}

/// The program a command line starts.
pub fn program(cmd: &str) -> &str {
    let first = cmd.split_whitespace().next().unwrap_or("");
    first.rsplit('/').next().unwrap_or(first)
}

/// Its name for people: what the menu calls it, else "firefox" → "Firefox".
pub fn label(cmd: &str) -> String {
    if let Some(name) = crate::launcher::name_of(cmd) {
        return name;
    }
    let p = program(cmd);
    if let Some((name, _)) = crate::launcher::app_of(p) {
        return name;
    }
    let mut c = p.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

impl Desk {
    pub fn run_bind(&mut self, key: char) {
        let Some((_, cmd)) = self.config.binds.iter().find(|(k, _)| *k == key).cloned() else { return };
        let prog = program(&cmd).to_lowercase();
        if !crate::state::which(cmd.split_whitespace().next().unwrap_or("")) {
            return self.say(&format!("{prog} isn't installed"));
        }
        self.close_launcher();
        self.close_settings();
        // by what it is, or (in a terminal) by what the terminal runs
        let names = self.gear_names();
        let is = |s: &str| s.to_lowercase().replace(' ', "-").starts_with(&prog);
        let open = (0..self.gears.len()).find(|&i| is(&crate::cockpit::window_app(&self.gears[i])) || names.get(i).is_some_and(|n| is(n)));
        match open {
            // go to it; when it is in front already, another window
            Some(i) if self.home || i != self.focused() => self.select(i),
            _ if crate::launcher::app_of(&prog).is_some_and(|(_, terminal)| terminal) => {
                let term = self.terminal_cmd();
                self.spawn_shell(&format!("{term} -e {cmd}"));
            }
            _ => self.spawn_shell(&cmd),
        }
    }

    pub fn set_bind(&mut self, key: char, cmd: String) {
        self.config.binds.retain(|(k, _)| *k != key);
        let name = key.to_ascii_uppercase();
        if cmd.is_empty() {
            self.say(&format!("{name} does nothing now"));
        } else {
            self.say(&format!("{name} starts {}", label(&cmd)));
            self.config.binds.push((key, cmd));
            self.config.binds.sort();
        }
        self.config.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines() {
        assert_eq!(parse("B firefox"), Some(('b', "firefox".into())));
        assert_eq!(parse("e nautilus --new-window"), Some(('e', "nautilus --new-window".into())));
        assert_eq!(parse("q firefox"), None);
        assert_eq!(parse("ab firefox"), None);
        assert_eq!(program("/usr/bin/firefox -p"), "firefox");
    }
}
