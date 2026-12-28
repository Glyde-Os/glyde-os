//! Settings that last: ~/.config/glyde/glyde.conf, plain `key = value` lines.

use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum Wall {
    /// drawn by Glyde, moving only while it can be seen
    Live(String),
    Image(PathBuf),
}

#[derive(Clone, Debug)]
pub struct Config {
    pub wallpaper: Wall,
    /// the look: "today", or a period theme (era.rs ERAS), and whether its own road is the wallpaper
    pub theme: String,
    pub theme_road: bool,
    /// in a period: its own photo is the wallpaper (when theme_road is off)
    pub theme_photo: bool,
    /// which of a period's photos (by its year)
    pub photo: std::collections::BTreeMap<String, PathBuf>,
    /// accent colour name, see cockpit::ACCENTS
    pub accent: String,
    /// "auto" (Super in a real session, Alt when nested), "alt" or "super"
    pub mod_key: String,
    /// xkb layout ("ee", "us", ...); empty: from the system
    pub keyboard: String,
    /// lock the screen after this many quiet minutes (0: never)
    pub lock_after: u32,
    /// the lock program, or "auto" (hyprlock, else swaylock)
    pub lock: String,
    /// switch the screen off after this many quiet minutes (0: never); locked, after half a minute
    pub screen_off: u32,
    /// the car starts when you log in, and stops when you lock or leave
    pub ignition: bool,
    /// the dashboard stays in view on the road; else it goes away after the start
    pub dashboard: bool,
    /// the dash along the top of the screen, and see-through
    pub dash_top: bool,
    pub dash_clear: bool,
    /// AXEL answers aloud: "asked" (when asked aloud), "always", "off"
    pub axel_voice: String,
    /// do not disturb: messages wait in the list without showing
    pub dnd: bool,
    /// the road dances to the music
    pub music: bool,
    /// the place whose weather the road shows; empty: none is asked for
    pub weather: String,
    /// with another screen plugged in: "mirror" (both the same), "other" or "this" (the laptop)
    pub screens: String,
    /// how large everything is drawn: "auto" (from the screen's size), or 1, 1.25, 1.5, 1.75, 2, 2.5, 3
    pub scale: String,
    /// other programs wear Glyde's colours (dress.rs)
    pub dress: bool,
    /// look for system updates once a day
    pub updates: bool,
    /// the user's own keys (binds.rs)
    pub binds: Vec<(char, String)>,
    /// a calendar to show on the road (agenda.rs): an .ics address (https://...) or file; empty: none
    pub calendar: String,
    /// at login, the apps and seats of the last drive come back (trips.rs)
    pub resume: bool,
    /// AXEL's brain (axel.rs Brain): claude, gemini, codex, local, off; empty: not chosen yet
    pub brain: String,
    /// side by side: the left app's part of the width, in percent
    pub split: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self { wallpaper: Wall::Live("drive".into()), theme: "today".into(), theme_road: true, theme_photo: false, photo: Default::default(), accent: "cyan".into(), mod_key: "auto".into(), keyboard: String::new(), lock_after: 10, lock: "auto".into(), screen_off: 15, ignition: true, dashboard: false, dash_top: false, dash_clear: false, axel_voice: "always".into(), dnd: false, music: true, weather: String::new(), screens: "mirror".into(), scale: "auto".into(), dress: true, updates: true, binds: crate::binds::defaults(), calendar: String::new(), resume: true, brain: String::new(), split: crate::cockpit::SPLIT }
    }
}

/// ~/.config
pub fn folder() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn path() -> PathBuf {
    folder().join("glyde/glyde.conf")
}

impl Config {
    pub fn load() -> Self {
        let mut c = Config::default();
        let Ok(text) = std::fs::read_to_string(path()) else { return c };
        let mut binds: Option<Vec<(char, String)>> = None;
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "wallpaper" => {
                    if let Some(name) = v.strip_prefix("live:") {
                        c.wallpaper = Wall::Live(name.into());
                    } else if let Some(p) = v.strip_prefix("image:") {
                        c.wallpaper = Wall::Image(p.into());
                    }
                }
                "theme" => c.theme = if crate::era::known(v) { v.into() } else { "today".into() },
                "theme_road" => c.theme_road = v != "off",
                "theme_photo" => c.theme_photo = v == "on",
                k if k.starts_with("photo_") && !v.is_empty() => {
                    c.photo.insert(k["photo_".len()..].to_string(), v.into());
                }
                "accent" => c.accent = v.into(),
                "mod" => c.mod_key = v.into(),
                "keyboard" => c.keyboard = v.into(),
                "lock_after" => c.lock_after = v.parse().unwrap_or(c.lock_after),
                "lock" => c.lock = v.into(),
                "ignition" => c.ignition = v != "off",
                "dashboard" => c.dashboard = v == "on",
                "dash" => c.dash_top = v == "top",
                "dash_clear" => c.dash_clear = v == "on",
                "dnd" => c.dnd = v == "on",
                "axel_voice" => c.axel_voice = if ["asked", "always", "off"].contains(&v) { v.to_string() } else { "always".into() },
                "music" => c.music = v != "off",
                "brain" => c.brain = if ["claude", "gemini", "codex", "local", "off"].contains(&v) { v.to_string() } else { String::new() },
                // (one line for each; "none" when the user wants none)
                "bind" => binds.get_or_insert_with(Vec::new).extend(crate::binds::parse(v)),
                "screens" => c.screens = v.into(),
                "scale" => c.scale = if crate::scale::parse(v).is_some() { v.to_string() } else { "auto".into() },
                "split" => c.split = v.parse().ok().filter(|s| (20.0..=80.0).contains(s)).unwrap_or(c.split),
                "dress" => c.dress = v != "off",
                "updates" => c.updates = v != "off",
                "weather" => c.weather = v.into(),
                "calendar" => c.calendar = v.into(),
                "resume" => c.resume = v != "off",
                "screen_off" => c.screen_off = v.parse().unwrap_or(c.screen_off),
                _ => {}
            }
        }
        if let Some(b) = binds {
            c.binds = b;
        }
        c
    }

    /// The wallpaper to show: a period theme brings its road, until another one is chosen.
    pub fn wall(&self) -> Wall {
        if crate::era::on() && self.theme_road {
            return Wall::Live("drive".into());
        }
        if crate::era::on() && self.theme_photo {
            // the one chosen in this period, or its first
            let all = crate::era::photos();
            let chosen = crate::era::year().and_then(|y| self.photo.get(y)).filter(|p| all.contains(p));
            return match chosen.or(all.first()) {
                Some(p) => Wall::Image(p.clone()),
                None => Wall::Live("drive".into()),
            };
        }
        self.wallpaper.clone()
    }

    pub fn save(&self) {
        let wall = match &self.wallpaper {
            Wall::Live(n) => format!("live:{n}"),
            Wall::Image(p) => format!("image:{}", p.display()),
        };
        let text = format!(
            "# Glyde settings (the settings page writes this file)\nwallpaper = {wall}\naccent = {}\nmod = {}\nkeyboard = {}\n# minutes before the screen locks (0: never), and the lock program\nlock_after = {}\nlock = {}\n# minutes before the screen switches off (0: never)\nscreen_off = {}\n# the start when you log in, the road and the music (on, off), and the place whose weather it shows\nignition = {}\n# the dashboard stays on the road (on), or goes away after the start (off)\ndashboard = {}\nmusic = {}\nweather = {}\n",
            self.accent, self.mod_key, self.keyboard, self.lock_after, self.lock, self.screen_off,
            if self.ignition { "on" } else { "off" }, if self.dashboard { "on" } else { "off" }, if self.music { "on" } else { "off" }, self.weather
        );
        let binds = match self.binds.is_empty() {
            true => "bind = none\n".to_string(),
            false => self.binds.iter().map(|(k, c)| format!("bind = {} {c}\n", k.to_ascii_uppercase())).collect(),
        };
        let on = |b| if b { "on" } else { "off" };
        let text = text + &format!(
            "# other programs wear Glyde's colours, and system updates are looked for once a day\ndress = {}\nupdates = {}\n# with another screen plugged in: mirror, other, this\nscreens = {}\n# how large everything is drawn: auto (from the screen's size), 1, 1.25, 1.5, 1.75, 2, 2.5, 3\nscale = {}\n# the dash: along the bottom or the top, and see-through (on, off; or double-click it)\ndash = {}\ndash_clear = {}\n# AXEL answers aloud: asked (when you ask him aloud, Mod+A), always, off\naxel_voice = {}\n# do not disturb: messages wait in Mod+M without showing (on, off)\ndnd = {}\n# a calendar shown as signs on the road: an .ics address (your calendar's secret iCal link) or file\ncalendar = {}\n# at login the apps of the last drive come back, in their seats (on, off)\nresume = {}\n# AXEL's brain: claude, gemini, codex (ChatGPT), local, off (Settings > AXEL sets it up)\nbrain = {}\n# two apps side by side: the left one's part of the width, in percent (drag the line between them)\nsplit = {:.1}\n",
            on(self.dress), on(self.updates), self.screens, self.scale, if self.dash_top { "top" } else { "bottom" }, on(self.dash_clear), self.axel_voice, on(self.dnd), self.calendar, on(self.resume), self.brain, self.split
        );
        let text = text + &format!(
            "# the look: today, 1900, 1910, 1920; and whether a period's own road is the wallpaper (on), or the one above (off), or its photo (theme_photo on)\ntheme = {}\ntheme_road = {}\ntheme_photo = {}\n",
            self.theme, on(self.theme_road), on(self.theme_photo)
        );
        let text = self.photo.iter().fold(text, |t, (y, p)| t + &format!("photo_{y} = {}\n", p.display()));
        let text = text + "# your own keys, with Super\n" + &binds;
        let p = path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&p, text) {
            tracing::warn!("settings not saved: {e}");
        }
        // the login screen wears the look of whoever drove last
        if !crate::greeter::asked() {
            crate::greeter::share_look(self);
        }
    }
}
