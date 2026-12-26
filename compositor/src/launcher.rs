//! The drive line: Mod+Space (or a click on the dash), type, Enter.
//! One field for everything: apps (from the system's .desktop files), quick math, and AXEL.

use crate::radio::{self, Radio};
use std::{path::PathBuf, time::Duration};

use crate::Desk;

pub const MAX_APPS: usize = 6;
/// Rows seen at once; the others scroll into view (arrows, Page Up/Down, Home/End, the wheel).
pub const SHOWN: usize = 8;

#[derive(Clone, Debug)]
pub struct App {
    pub name: String,
    /// the Icon= of its .desktop file (a name in the icon theme, or a path)
    pub icon: String,
    exec: String,
    terminal: bool,
    /// lowercased name + generic name + keywords, for matching
    words: String,
}

#[derive(Clone, Debug)]
pub enum Row {
    /// "= 42" for a line that is arithmetic
    Answer(String),
    App(App),
    /// hand the line to AXEL
    Axel(String),
    /// a notification that came in
    Note(crate::notify::Note),
    /// a file or folder in the home folder
    File(PathBuf),
    /// a section of the settings page
    Setting(usize),
    /// a picture of the screen, as the Print key takes
    Shot,
    /// a saved trip (trips.rs): its apps in their seats
    Trip(String),
    /// a Claude Code conversation
    Chat(crate::claude::Chat),
    NewChat,
    /// a power mode, and whether it is the one on
    Mode(crate::mode::Mode, bool),
    /// "power mode" typed: the list of them
    Modes,
    /// "drive through time" typed
    Journey,
    /// lock, sleep, log out...; true once it was asked to make sure
    Power(crate::power::Power, bool),
    /// the place whose weather the road shows ("": none)
    Weather(String),
    /// the list of networks, or of devices
    Radio(Radio),
    Net(radio::Net),
    Device(radio::Device),
    /// switch it: what it should become
    Switch(Radio, bool),
    /// nothing to choose: why
    Quiet(&'static str),
    /// join with the password typed, and see what was typed
    Join(radio::Net, bool),
    Show(bool),
    Pair(radio::Pairing, bool),
    /// a key of the user's own and what it starts ("": nothing any more)
    Bind(char, String),
    /// do not disturb: what it is now
    Dnd(bool),
    /// clear every message
    ClearAll(usize),
    /// an app to get from the store (store.rs)
    /// (asked for with "get", or Enter was pressed once already)
    Get(crate::store::Entry, bool),
    /// an app got from the store, to remove; true once asked to make sure
    Remove(crate::store::Entry, bool),
}

impl Row {
    /// A button at the row's end that throws it away (the first click asks): its word, and whether it asks now.
    pub fn end_button(&self) -> Option<(&'static str, bool)> {
        match self {
            Row::Chat(c) => Some(("Delete", c.sure)),
            Row::Net(n) if n.saved.is_some() => Some(("Forget", n.sure)),
            Row::Device(d) if d.paired => Some(("Forget", d.sure)),
            _ => None,
        }
    }

    pub fn section(&self) -> &'static str {
        match self {
            Row::Answer(_) => "ANSWER",
            Row::App(_) => "APPS",
            Row::Axel(_) => "AXEL",
            Row::Note(_) | Row::Dnd(_) | Row::ClearAll(_) => "MESSAGES",
            Row::File(_) => "FILES",
            Row::Setting(_) => "SETTINGS",
            Row::Shot => "SCREEN",
            Row::Trip(_) => "TRIPS",
            Row::Power(..) => "POWER",
            Row::Mode(..) | Row::Modes => "POWER MODE",
            Row::Journey => "THEME",
            Row::Weather(_) => "WEATHER",
            Row::Bind(..) => "KEYS",
            Row::Net(_) | Row::Join(..) | Row::Show(_) => "WI-FI",
            Row::Device(_) | Row::Pair(..) => "BLUETOOTH",
            Row::Radio(_) | Row::Switch(..) | Row::Quiet(_) => "RADIO",
            Row::Chat(_) | Row::NewChat => "CLAUDE CONVERSATIONS",
            Row::Get(..) => "GET APPS",
            Row::Remove(..) => "REMOVE APPS",
        }
    }
    pub fn label(&self) -> String {
        match self {
            Row::Answer(a) => format!("= {a}"),
            Row::App(a) => a.name.clone(),
            Row::Axel(q) => format!("Ask AXEL: \u{201c}{q}\u{201d}"),
            Row::Note(n) => n.line(),
            Row::File(p) => p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
            Row::Setting(i) => format!("Settings: {}", crate::settings::SECTIONS[*i]),
            Row::Shot => "Take a screenshot".into(),
            Row::Trip(t) => format!("Trip: {t}"),
            Row::Chat(c) => c.title.clone(),
            Row::NewChat => "New conversation".into(),
            Row::Power(p, _) => p.label().into(),
            Row::Modes => "Power mode: saver, balanced, performance".into(),
            Row::Journey => "Drive through time  \u{2014}  1900, 1910, 1920 and back".into(),
            Row::Mode(m, _) => format!("{}  \u{2014}  {}", m.label(), m.about()),
            Row::Radio(r) => radio_name(*r).into(),
            Row::Net(n) => n.ssid.clone(),
            Row::Device(d) => d.name.clone(),
            Row::Switch(r, on) => format!("Switch {} {}", radio_name(*r), if *on { "on" } else { "off" }),
            Row::Quiet(s) => s.to_string(),
            Row::Join(n, _) => format!("Join {}", n.ssid),
            Row::Show(on) => if *on { "Hide the password" } else { "Show the password" }.into(),
            Row::Pair(p, true) if p.code.is_empty() => format!("Yes, pair with {}", p.name),
            Row::Pair(p, true) => format!("Yes, {} shows {}", p.name, p.code),
            Row::Pair(_, false) => "No".into(),
            Row::Bind(k, c) if c.is_empty() => format!("{} does nothing", k.to_ascii_uppercase()),
            Row::Bind(k, c) => format!("{} starts {}", k.to_ascii_uppercase(), crate::binds::label(c)),
            Row::Weather(w) if w.is_empty() => "No weather on the road".into(),
            Row::Weather(w) => format!("The weather in {w} on the road"),
            Row::Dnd(true) => "Do not disturb is on: messages wait here quietly".into(),
            Row::Dnd(false) => "Do not disturb".into(),
            Row::ClearAll(n) => format!("Clear all {n} messages"),
            Row::Get(e, _) if e.summary.is_empty() => e.name.clone(),
            Row::Get(e, _) => format!("{}  \u{2014}  {}", e.name, e.summary),
            Row::Remove(e, _) => format!("Remove {}", e.name),
        }
    }
    pub fn hint(&self) -> String {
        match self {
            Row::Answer(_) => String::new(),
            Row::App(_) => "start".into(),
            Row::Axel(_) => "enter".into(),
            Row::Note(n) => ago(n.at.elapsed().as_secs()),
            Row::File(p) => crate::files::folder_of(p),
            Row::Setting(_) => "open".into(),
            Row::Shot => "Print".into(),
            Row::Trip(_) => "set off".into(),
            Row::Chat(c) if c.sure && c.pid.is_some() => "open: close it first".into(),
            Row::Chat(c) if c.sure => "again: to the trash".into(),
            Row::Chat(c) if c.pid.is_some() => "open".into(),
            Row::Chat(c) => ago(c.at.elapsed().map(|d| d.as_secs()).unwrap_or(0)),
            Row::NewChat => "start".into(),
            Row::Radio(_) => "open".into(),
            Row::Net(n) if n.sure => "Delete again: forget it".into(),
            Row::Net(n) if n.active => format!("connected  {}%", n.strength),
            Row::Net(n) => {
                let what = match n.lock {
                    _ if n.saved.is_some() => "saved",
                    radio::Lock::Open | radio::Lock::Owe => "open",
                    radio::Lock::Other => "company",
                    _ => "password",
                };
                format!("{what}  {}%", n.strength)
            }
            Row::Device(d) if d.sure => "Delete again: forget it".into(),
            Row::Device(d) => {
                let how = if d.connected { "connected" } else if d.paired { "yours" } else { "new" };
                let bat = d.battery.map(|b| format!("  {b}%")).unwrap_or_default();
                format!("{}{}{how}{bat}", d.kind, if d.kind.is_empty() { "" } else { ", " })
            }
            Row::Join(_, false) => "8 letters or more".into(),
            Row::Join(..) => "enter".into(),
            Row::Switch(..) | Row::Quiet(_) | Row::Show(_) | Row::Pair(..) => String::new(),
            Row::Bind(..) => "with the shortcut key".into(),
            Row::Weather(w) if w.is_empty() => String::new(),
            Row::Weather(_) => "asks open-meteo.com".into(),
            Row::Power(_, true) => "closes apps: again".into(),
            Row::Power(crate::power::Power::LogOut, _) => "Shift + E".into(),
            Row::Power(crate::power::Power::Lock, _) => "L".into(),
            Row::Power(..) => String::new(),
            Row::Mode(_, true) => "on".into(),
            Row::Mode(..) => "switch".into(),
            Row::Modes => "open".into(),
            Row::Journey => "go".into(),
            Row::Dnd(on) => if *on { "switch off" } else { "switch on" }.into(),
            Row::ClearAll(_) => "enter".into(),
            Row::Get(e, _) if e.from() == crate::store::Source::Arch => "get: Arch \u{00b7} password".into(),
            Row::Get(..) => "get: Flathub".into(),
            Row::Remove(_, true) => "Enter again: removes it".into(),
            Row::Remove(e, _) => e.from().name().into(),
        }
    }
    /// One letter for the row's little icon tile.
    /// An app's own icon (its Icon= name), drawn in place of the letter once it is found.
    pub fn icon(&self) -> Option<&str> {
        match self {
            Row::App(a) if !a.icon.is_empty() => Some(&a.icon),
            _ => None,
        }
    }

    pub fn badge(&self) -> String {
        match self {
            Row::Answer(_) => "=".into(),
            Row::App(a) => a.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
            Row::Axel(_) => "A".into(),
            Row::Note(n) => n.app.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or("!".into()),
            Row::Setting(_) => "S".into(),
            Row::Shot => "S".into(),
            Row::Trip(_) => "T".into(),
            Row::Chat(_) => "C".into(),
            Row::NewChat => "+".into(),
            Row::Power(p, _) => p.badge().into(),
            Row::Mode(m, _) => m.badge().into(),
            Row::Modes => "P".into(),
            Row::Journey => "T".into(),
            Row::Weather(_) => "W".into(),
            Row::Radio(Radio::Wifi) | Row::Switch(Radio::Wifi, _) => "W".into(),
            Row::Radio(_) | Row::Switch(..) => "B".into(),
            Row::Net(n) => n.ssid.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
            Row::Device(d) => d.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
            Row::Join(..) => ">".into(),
            Row::Show(_) => "*".into(),
            Row::Quiet(_) => "-".into(),
            Row::Pair(_, yes) => if *yes { "Y" } else { "N" }.into(),
            Row::Bind(k, _) => k.to_ascii_uppercase().to_string(),
            Row::Dnd(_) => "Q".into(),
            Row::ClearAll(_) => "x".into(),
            Row::Get(e, _) | Row::Remove(e, _) => e.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
            Row::File(p) if p.is_dir() => "/".into(),
            Row::File(p) => p
                .extension()
                .and_then(|e| e.to_str()?.chars().next())
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or("F".into()),
        }
    }
}

#[derive(Default)]
pub struct Launcher {
    pub query: String,
    pub selected: usize,
    /// the first row seen (see `view`)
    pub top: usize,
    /// a touchpad's scrolling, not yet a whole row
    pub wheel: f32,
    pub rows: Vec<Row>,
    apps: Vec<App>,
    /// the newest notifications, shown while the line is empty
    notes: Vec<crate::notify::Note>,
    /// files found for the current query (they arrive a moment after typing)
    files: Vec<PathBuf>,
    /// AXEL is in a conversation: typing goes to him first
    pub axel_first: bool,
    /// opened from AXEL's light: only AXEL, no list (what is typed is the question)
    pub axel_only: bool,
    /// the list of Claude conversations instead of everything else
    pub claude: Option<Vec<crate::claude::Chat>>,
    /// the power list instead of everything else
    pub power: bool,
    /// the power modes instead of everything else: the ones this PC has, the one on, the battery
    pub modes: Option<(Vec<crate::mode::Mode>, Option<crate::mode::Mode>, String)>,
    /// every message kept, and do not disturb (Mod+M): what it is now
    pub messages: Option<bool>,
    /// Wi-Fi or Bluetooth instead of everything else, and what was seen
    pub radio: Option<Radio>,
    seen: Option<radio::Seen>,
    /// the line is the password of this network
    pub secret: Option<radio::Net>,
    pub show: bool,
    pub pairing: Option<radio::Pairing>,
}

/// Networks or devices shown at once; typing finds the others.
const MAX_RADIO: usize = 9;

fn radio_name(r: Radio) -> &'static str {
    match r {
        Radio::Wifi => "Wi-Fi",
        Radio::Bluetooth => "Bluetooth",
    }
}

/// Conversations shown at once; typing finds the others.
const MAX_CHATS: usize = 9;

/// Apps to get shown for "get <words>", and for a line that names no app of the PC.
const STORE_MANY: usize = 10;
const STORE_FEW: usize = 2;

/// Notifications shown on top of an empty drive line.
const NOTES_SHOWN: usize = 3;

/// Words that lead to a settings section.
fn setting_for(q: &str) -> Option<usize> {
    if q.len() < 3 {
        return None;
    }
    use crate::settings::*;
    const WORDS: &[(&str, usize)] = &[
        ("settings", WALLPAPER),
        ("preferences", WALLPAPER),
        ("wallpaper", WALLPAPER),
        ("background", WALLPAPER),
        ("look", LOOK),
        ("accent", LOOK),
        ("colour", LOOK),
        ("color", LOOK),
        ("theme", THEME),
        ("era", THEME),
        ("1900", THEME),
        ("1910", THEME),
        ("1920", THEME),
        ("sound", SOUND),
        ("volume", SOUND),
        ("audio", SOUND),
        ("display", DISPLAY),
        ("brightness", DISPLAY),
        ("screen", DISPLAY),
        ("keys", KEYS),
        ("keyboard", KEYS),
        ("shortcuts", KEYS),
        ("update", UPDATE),
        ("upgrade", UPDATE),
        ("about", ABOUT),
        ("report a problem", ABOUT),
        ("problem", ABOUT),
        ("bug", ABOUT),
        ("feedback", ABOUT),
    ];
    WORDS.iter().find(|(w, _)| w.starts_with(q)).map(|(_, i)| *i)
}

fn ago(s: u64) -> String {
    match s {
        0..=59 => "now".into(),
        60..=3599 => format!("{} min", s / 60),
        3600..=86399 => format!("{} h", s / 3600),
        86400..=172799 => "1 day".into(),
        _ => format!("{} days", s / 86400),
    }
}

fn app_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match std::env::var_os("XDG_DATA_HOME") {
        Some(d) => dirs.push(PathBuf::from(d)),
        None => dirs.extend(home.map(|h| h.join(".local/share"))),
    }
    let sys = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    dirs.extend(sys.split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
    dirs.into_iter().map(|d| d.join("applications")).collect()
}

fn parse(text: &str) -> Option<App> {
    let (mut name, mut exec, mut generic, mut keywords, mut icon) = (None, None, String::new(), String::new(), String::new());
    let (mut terminal, mut hidden, mut in_entry, mut is_app) = (false, false, false, false);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        match k.trim() {
            "Name" => name = Some(v.trim().to_string()),
            "GenericName" => generic = v.to_lowercase(),
            "Keywords" => keywords = v.to_lowercase().replace(';', " "),
            "Exec" => exec = Some(v.trim().to_string()),
            "Icon" => icon = v.trim().to_string(),
            "Terminal" => terminal = v.trim() == "true",
            "NoDisplay" | "Hidden" => hidden |= v.trim() == "true",
            "Type" => is_app = v.trim() == "Application",
            _ => {}
        }
    }
    let (name, exec) = (name?, exec?);
    if hidden || !is_app {
        return None;
    }
    // drop the field codes (%u, %F, ...): nothing is passed to the app
    let exec = exec
        .split_whitespace()
        .filter(|w| !(w.len() == 2 && w.starts_with('%')))
        .collect::<Vec<_>>()
        .join(" ")
        .replace("%%", "%");
    let words = format!("{} {generic} {keywords}", name.to_lowercase());
    Some(App { name, icon, exec, terminal, words })
}

/// "open notes", "start notes": the part after the first word.
fn opened(q: &str) -> Option<&str> {
    let (first, rest) = q.split_once(' ')?;
    let rest = rest.trim();
    (matches!(first, "open" | "start" | "launch") && rest.chars().count() >= 2).then_some(rest)
}

/// What starts the app people call `said`: its whole name ("Glyde Notes"), or a part that begins
/// one of its words ("notes"). Text apps are left out: they'd need a terminal around them.
fn command_for(apps: &[App], said: &str) -> Option<String> {
    let said = said.trim().to_lowercase();
    let whole = |a: &&App| a.name.to_lowercase() == said;
    let part = |a: &&App| {
        let n = a.name.to_lowercase();
        n.match_indices(&said).any(|(i, _)| i == 0 || n[..i].ends_with(' '))
    };
    let mut windows = apps.iter().filter(|a| !a.terminal);
    let app = windows.clone().find(whole).or_else(|| windows.find(part))?;
    Some(app.exec.clone())
}

/// The app started by exactly this command line.
pub fn name_of(exec: &str) -> Option<String> {
    known_apps().into_iter().find(|a| a.exec == exec).map(|a| a.name)
}

static APPS: std::sync::Mutex<Vec<App>> = std::sync::Mutex::new(Vec::new());

/// The apps as last read, at once; they are read again in a thread for the next time.
fn known_apps() -> Vec<App> {
    let known = APPS.lock().map(|a| a.clone()).unwrap_or_default();
    refresh_apps();
    if known.is_empty() {
        return load_apps();
    }
    known
}

/// What the menu calls the app that this program is, and whether it lives in a terminal.
pub fn app_of(prog: &str) -> Option<(String, bool)> {
    let apps = APPS.lock().ok()?;
    let of = |a: &&App| crate::binds::program(&a.exec).eq_ignore_ascii_case(prog);
    // (the plainest of its entries: "Firefox" before "Firefox, private window")
    apps.iter().filter(of).min_by_key(|a| a.exec.len()).map(|a| (a.name.clone(), a.terminal))
}

pub fn refresh_apps() {
    std::thread::spawn(|| {
        let apps = load_apps();
        if let Ok(mut a) = APPS.lock() {
            *a = apps;
        }
    });
}

/// Parts of apps that aren't apps to start: the terminal's server and client.
const HIDE: &[&str] = &["foot-server.desktop", "footclient.desktop"];

/// Every app the menu should show; a user's own file wins over the system one with the same name.
pub fn load_apps() -> Vec<App> {
    let mut seen = std::collections::HashSet::new();
    let mut apps = Vec::new();
    for dir in app_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            if path.extension().map(|x| x != "desktop").unwrap_or(true) {
                continue;
            }
            if !seen.insert(e.file_name()) || HIDE.iter().any(|h| e.file_name() == *h) {
                continue;
            }
            if let Some(app) = std::fs::read_to_string(&path).ok().and_then(|t| parse(&t)) {
                apps.push(app);
            }
        }
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps.dedup_by(|a, b| a.name == b.name);
    apps
}

// ---- quick math: + - * / % ^ ( ), decimals with . or ,

struct Calc<'a> {
    s: &'a [u8],
    i: usize,
}

impl Calc<'_> {
    fn peek(&mut self) -> Option<u8> {
        while self.s.get(self.i) == Some(&b' ') {
            self.i += 1;
        }
        self.s.get(self.i).copied()
    }
    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        while let Some(op @ (b'+' | b'-')) = self.peek() {
            self.i += 1;
            let r = self.term()?;
            v = if op == b'+' { v + r } else { v - r };
        }
        Some(v)
    }
    fn term(&mut self) -> Option<f64> {
        let mut v = self.power()?;
        while let Some(op @ (b'*' | b'/' | b'%' | b'x')) = self.peek() {
            self.i += 1;
            let r = self.power()?;
            v = match op {
                b'/' => v / r,
                b'%' => v % r,
                _ => v * r,
            };
        }
        Some(v)
    }
    fn power(&mut self) -> Option<f64> {
        let base = self.unary()?;
        if self.peek() == Some(b'^') {
            self.i += 1;
            return Some(base.powf(self.power()?));
        }
        Some(base)
    }
    fn unary(&mut self) -> Option<f64> {
        match self.peek()? {
            b'-' => {
                self.i += 1;
                Some(-self.unary()?)
            }
            b'+' => {
                self.i += 1;
                self.unary()
            }
            b'(' => {
                self.i += 1;
                let v = self.expr()?;
                (self.peek() == Some(b')')).then(|| self.i += 1)?;
                Some(v)
            }
            _ => {
                let start = self.i;
                while matches!(self.s.get(self.i), Some(b'0'..=b'9' | b'.' | b',')) {
                    self.i += 1;
                }
                std::str::from_utf8(&self.s[start..self.i]).ok()?.replace(',', ".").parse().ok()
            }
        }
    }
}

/// The answer, if the whole line is arithmetic with at least one operator.
pub fn calculate(line: &str) -> Option<String> {
    let line = line.trim();
    if !line.bytes().any(|b| b"+-*/%^x(".contains(&b)) || !line.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    if !line.bytes().all(|b| b" 0123456789.,+-*/%^x()".contains(&b)) {
        return None;
    }
    let mut c = Calc { s: line.as_bytes(), i: 0 };
    let v = c.expr()?;
    if c.peek().is_some() || !v.is_finite() {
        return None;
    }
    if v.fract() == 0.0 && v.abs() < 1e15 {
        return Some(format!("{}", v as i64));
    }
    let s = format!("{v:.8}");
    Some(s.trim_end_matches('0').trim_end_matches('.').to_string())
}

impl Launcher {
    pub fn open(notes: &[crate::notify::Note]) -> Self {
        let notes = notes.iter().take(NOTES_SHOWN).cloned().collect();
        let mut apps = known_apps();
        // Claude Code, when installed: a terminal app of its own
        if let Some(cli) = crate::axel::claude_cli() {
            apps.retain(|a| a.name != "Claude Code");
            apps.push(App {
                name: "Claude Code".into(),
                icon: String::new(),
                exec: format!("'{}'", cli.display()),
                terminal: true,
                words: "claude code ai assistant anthropic programming chat".into(),
            });
        }
        crate::store::warm();
        let mut l = Self { apps, notes, ..Default::default() };
        l.filter();
        l
    }

    pub fn open_claude() -> Self {
        let mut l = Self { claude: Some(Vec::new()), ..Default::default() };
        l.filter();
        l
    }

    pub fn open_messages(notes: &[crate::notify::Note], dnd: bool) -> Self {
        let mut l = Self { notes: notes.to_vec(), messages: Some(dnd), ..Default::default() };
        l.filter();
        l
    }

    pub fn open_power() -> Self {
        let mut l = Self { power: true, ..Default::default() };
        l.filter();
        l
    }

    pub fn open_modes(have: Vec<crate::mode::Mode>, on: Option<crate::mode::Mode>, battery: String) -> Self {
        let mut l = Self { modes: Some((have, on, battery)), ..Default::default() };
        l.filter();
        l
    }

    pub fn open_radio(radio: Radio) -> Self {
        let mut l = Self { radio: Some(radio), ..Default::default() };
        l.filter();
        l
    }

    /// The drive line itself, not one of its lists.
    pub fn plain(&self) -> bool {
        self.claude.is_none() && !self.power && self.modes.is_none() && self.radio.is_none() && self.messages.is_none()
    }

    /// What the empty line asks.
    pub fn prompt(&self) -> String {
        if self.power {
            return "Lock, sleep, log out, restart, shut down".into();
        }
        if let Some((_, _, battery)) = &self.modes {
            return if battery.is_empty() { "Power mode?".into() } else { format!("{battery}. Power mode?") };
        }
        match (&self.secret, &self.pairing) {
            (Some(n), _) => return format!("Password for {}", n.ssid),
            (_, Some(p)) => return format!("Pair with {}?", p.name),
            _ => {}
        }
        match self.radio {
            Some(Radio::Wifi) => "Which network?",
            Some(Radio::Bluetooth) => "Which device?",
            None if self.claude.is_some() => "Which conversation?",
            None if self.messages.is_some() && self.notes.is_empty() => "No messages",
            None if self.messages.is_some() => "Messages: Enter goes there, Delete clears one",
            None if self.axel_only => "Ask AXEL\u{2026}",
            None => "Where to?  apps, math, or ask AXEL",
        }
        .into()
    }

    /// What is around, read again: the selection stays where it was.
    pub fn set_seen(&mut self, mut seen: radio::Seen) {
        if let Some(old) = &self.seen {
            radio::keep_order(&old.nets, &mut seen.nets, |a, b| a.ssid == b.ssid);
            radio::keep_order(&old.devices, &mut seen.devices, |a, b| a.path == b.path);
        }
        let key = |r: &Row| match r {
            Row::Net(n) => Some(n.ssid.clone()),
            Row::Device(d) => Some(d.path.clone()),
            Row::Switch(..) => Some("switch".into()),
            Row::Radio(_) => Some("other".into()),
            _ => None,
        };
        let was = self.rows.get(self.selected).map(|r| (key(r), matches!(r, Row::Net(n) if n.sure) || matches!(r, Row::Device(d) if d.sure)));
        // the first look puts the selection on top
        let first = self.seen.is_none();
        let sel = self.selected;
        self.seen = Some(seen);
        self.filter();
        self.selected = sel.min(self.rows.len().saturating_sub(1));
        if let (Some((Some(k), sure)), false) = (was, first) {
            if let Some(i) = self.rows.iter().position(|r| key(r).as_ref() == Some(&k)) {
                self.selected = i;
                match &mut self.rows[i] {
                    Row::Net(n) => n.sure = sure,
                    Row::Device(d) => d.sure = sure,
                    _ => {}
                }
            }
        }
    }

    /// Something was picked: the whole list again, with the same line selected.
    fn search_done(&mut self) {
        let Some(picked) = self.rows.get(self.selected).map(Row::label) else { return };
        self.query.clear();
        self.filter();
        self.selected = self.rows.iter().position(|r| r.label() == picked).unwrap_or(0);
    }

    fn radio_rows(&self, radio: Radio, q: &str) -> Vec<Row> {
        if let Some(p) = &self.pairing {
            return vec![Row::Pair(p.clone(), true), Row::Pair(p.clone(), false)];
        }
        if let Some(n) = &self.secret {
            // (the rules of the standard)
            let fits = (8..=64).contains(&self.query.len());
            return vec![Row::Join(n.clone(), fits), Row::Show(self.show)];
        }
        let mut rows = Vec::new();
        let hit = |name: &str| q.is_empty() || name.to_lowercase().contains(q);
        let other = if radio == Radio::Wifi { Radio::Bluetooth } else { Radio::Wifi };
        match &self.seen {
            None => rows.push(Row::Quiet("Looking around\u{2026}")),
            Some(s) if !s.there => rows.push(Row::Quiet(match radio {
                Radio::Wifi => "No Wi-Fi here (or NetworkManager isn't running)",
                Radio::Bluetooth => "No Bluetooth here (or its service isn't running)",
            })),
            Some(s) if !s.on => rows.push(Row::Switch(radio, true)),
            Some(s) => {
                rows.extend(s.nets.iter().filter(|n| hit(&n.ssid)).take(MAX_RADIO).cloned().map(Row::Net));
                rows.extend(s.devices.iter().filter(|d| hit(&d.name)).take(MAX_RADIO).cloned().map(Row::Device));
                if rows.is_empty() {
                    rows.push(Row::Quiet("Nothing found yet"));
                }
                if q.is_empty() {
                    rows.push(Row::Switch(radio, false));
                }
            }
        }
        rows.push(Row::Radio(other));
        rows
    }

    /// Delete on a network or device: the first press asks, the second returns it.
    fn delete_radio(&mut self) -> Option<Row> {
        let row = self.rows.get_mut(self.selected)?;
        let sure = match row {
            Row::Net(n) if n.saved.is_some() => &mut n.sure,
            Row::Device(d) if d.paired => &mut d.sure,
            _ => return None,
        };
        *sure = !*sure;
        (!*sure).then(|| row.clone())
    }

    /// The conversations, read a moment after the list opened.
    pub fn set_chats(&mut self, chats: Vec<crate::claude::Chat>) {
        self.claude = Some(chats);
        self.filter();
    }

    /// Delete on a conversation: the first press asks, the second returns it.
    pub fn delete_chat(&mut self) -> Option<crate::claude::Chat> {
        let Some(Row::Chat(c)) = self.rows.get_mut(self.selected) else { return None };
        if c.sure {
            return Some(c.clone());
        }
        c.sure = true;
        None
    }

    pub fn filter(&mut self) {
        let q = self.query.trim().to_lowercase();
        if self.power {
            // (at the login screen there's nothing to lock or log out of)
            let here = |p: &crate::power::Power| !(crate::greeter::on() && matches!(p, crate::power::Power::Lock | crate::power::Power::LogOut));
            let hit = |p: &&crate::power::Power| here(p) && (q.is_empty() || p.label().to_lowercase().contains(&q));
            self.rows = crate::power::ALL.iter().filter(hit).map(|p| Row::Power(*p, false)).collect();
            self.selected = 0;
            return;
        }
        if let Some((have, on, _)) = &self.modes {
            let hit = |m: &&crate::mode::Mode| q.is_empty() || m.label().to_lowercase().contains(&q);
            self.rows = have.iter().filter(hit).map(|m| Row::Mode(*m, Some(*m) == *on)).collect();
            self.selected = self.rows.iter().position(|r| matches!(r, Row::Mode(_, true))).unwrap_or(0);
            return;
        }
        if let Some(dnd) = self.messages {
            let hit = |n: &&crate::notify::Note| q.is_empty() || n.line().to_lowercase().contains(&q);
            self.rows = vec![Row::Dnd(dnd)];
            self.rows.extend(self.notes.iter().filter(hit).cloned().map(Row::Note));
            if self.notes.len() > 1 {
                self.rows.push(Row::ClearAll(self.notes.len()));
            }
            // the newest message first, not the switch
            self.selected = if self.rows.len() > 1 { 1 } else { 0 };
            self.top = 0;
            return;
        }
        if let Some(r) = self.radio {
            self.rows = self.radio_rows(r, &q);
            self.selected = 0;
            return;
        }
        if self.axel_only {
            self.rows = if q.is_empty() { Vec::new() } else { vec![Row::Axel(self.query.trim().to_string())] };
            self.selected = 0;
            self.top = 0;
            return;
        }
        if let Some(chats) = &self.claude {
            let hit = |c: &&crate::claude::Chat| q.is_empty() || c.title.to_lowercase().contains(&q);
            self.rows = chats.iter().filter(hit).take(MAX_CHATS).cloned().map(Row::Chat).collect();
            self.rows.push(Row::NewChat);
            self.selected = 0;
            return;
        }
        let mut rows = Vec::new();
        // "get <words>", "remove <words>": the store only
        if let Some((get, words)) = crate::store::asked(&self.query) {
            if get {
                let have: Vec<String> = self.apps.iter().map(|a| a.name.clone()).collect();
                rows.extend(crate::store::search(words, STORE_MANY, &have).into_iter().map(|e| Row::Get(e, true)));
            } else {
                rows.extend(crate::store::search_installed(words, STORE_MANY).into_iter().map(|e| Row::Remove(e, false)));
            }
            rows.push(Row::Axel(self.query.trim().to_string()));
            self.rows = rows;
            self.selected = 0;
            self.top = 0;
            return;
        }
        if q.is_empty() {
            rows.extend(self.notes.iter().cloned().map(Row::Note));
        }
        if let Some(i) = setting_for(&q) {
            rows.push(Row::Setting(i));
        }
        if q.len() >= 3 && ["screenshot", "take a screenshot", "take screenshot", "print screen", "printscreen", "prtsc"].iter().any(|w| w.starts_with(&q)) {
            rows.push(Row::Shot);
        }
        // trips: by their name, or all of them for "trip"
        if !q.is_empty() {
            let all = q.starts_with("trip") && "trips".starts_with(q.split_whitespace().next().unwrap_or(""));
            let want = q.strip_prefix("trip").map(str::trim).unwrap_or(&q).to_string();
            rows.extend(
                crate::trips::names()
                    .into_iter()
                    .filter(|t| (all && want.is_empty()) || (!want.is_empty() && t.to_lowercase().starts_with(&want)))
                    .map(Row::Trip),
            );
        }
        if let Some(w) = self.query.trim().get(..8).filter(|w| w.eq_ignore_ascii_case("weather ")).map(|_| self.query.trim()[8..].trim()) {
            rows.push(Row::Weather(if w.eq_ignore_ascii_case("off") { String::new() } else { w.to_string() }));
        }
        if let Some(b) = self.query.trim().get(..5).filter(|w| w.eq_ignore_ascii_case("bind ")).and_then(|_| crate::binds::parse(&self.query.trim()[5..])) {
            let (k, cmd) = b;
            // "bind t notes": a program, or an app by the name in the menu
            let cmd = match cmd.split_whitespace().next() {
                _ if cmd.eq_ignore_ascii_case("off") => String::new(),
                Some(p) if !crate::state::which(p) => command_for(&self.apps, &cmd).unwrap_or(cmd),
                _ => cmd,
            };
            rows.push(Row::Bind(k, cmd));
        }
        if let Some(a) = calculate(&q) {
            rows.push(Row::Answer(a));
        }
        // "open notes" is Notes
        let said = opened(&q);
        let mut scored: Vec<(u8, &App)> = self
            .apps
            .iter()
            .filter_map(|a| {
                let name = a.name.to_lowercase();
                if said.is_some_and(|s| name.split_whitespace().any(|w| w.starts_with(s)) || name.starts_with(s)) {
                    return Some((1, a));
                }
                let score = if q.is_empty() || name.starts_with(&q) {
                    0
                } else if name.split_whitespace().any(|w| w.starts_with(&q)) {
                    1
                } else if name.contains(&q) {
                    2
                } else if a.words.contains(&q) {
                    3
                } else {
                    return None;
                };
                Some((score, a))
            })
            .collect();
        scored.sort_by_key(|(s, _)| *s);
        // in a conversation AXEL comes first, but never before an app called by its name, or a sum
        let power = crate::power::called(&q);
        let modes = crate::mode::called(&q);
        let journey = crate::journey::called(&q);
        let called = radio::called(&q);
        let named = scored.first().is_some_and(|(s, _)| *s <= 1) || !rows.is_empty() || power.is_some() || called.is_some() || modes || journey;
        // nothing typed: every app (the list scrolls); something typed: the best few, so AXEL and files stay near
        let apps = if q.is_empty() { usize::MAX } else if self.files.is_empty() { MAX_APPS } else { MAX_APPS - 2 };
        rows.extend(scored.into_iter().take(apps).map(|(_, a)| Row::App(a.clone())));
        rows.extend(called.map(Row::Radio));
        rows.extend(power.map(|p| Row::Power(p, false)));
        if modes {
            rows.push(Row::Modes);
        }
        if journey {
            rows.insert(0, Row::Journey);
        }
        // a whole sentence is for AXEL, before the store's guesses
        let sentence = !named && !self.axel_first && q.split_whitespace().count() >= 3;
        if sentence {
            rows.push(Row::Axel(self.query.trim().to_string()));
        }
        // no app of the PC by that name: the best of the store's
        if !named && q.chars().count() >= 3 {
            let have: Vec<String> = self.apps.iter().map(|a| a.name.clone()).collect();
            rows.extend(crate::store::search(&q, STORE_FEW, &have).into_iter().map(|e| Row::Get(e, false)));
        }
        rows.extend(self.files.iter().cloned().map(Row::File));
        if !q.is_empty() && !sentence {
            if self.axel_first && !named {
                rows.insert(0, Row::Axel(self.query.trim().to_string()));
            } else {
                rows.push(Row::Axel(self.query.trim().to_string()));
            }
        }
        self.rows = rows;
        self.selected = 0;
        self.top = 0;
    }

    pub fn type_char(&mut self, c: char) {
        self.query.push(c);
        self.files.clear();
        self.filter();
    }

    pub fn backspace(&mut self) {
        self.query.pop();
        self.files.clear();
        self.filter();
    }

    /// The same line looked at again (the store's catalog came), the selection kept.
    pub fn refilter(&mut self) {
        let (sel, top) = (self.selected, self.top);
        self.filter();
        self.selected = sel.min(self.rows.len().saturating_sub(1));
        self.top = top.min(self.selected);
    }

    /// Files found for the query: added without moving the selection.
    pub fn set_files(&mut self, files: Vec<PathBuf>) {
        let sel = self.selected;
        self.files = files;
        self.filter();
        self.selected = sel.min(self.rows.len().saturating_sub(1));
    }

    /// A message went away (cleared, or closed by its app): out of the list too.
    pub fn forget_note(&mut self, id: u32) {
        if self.notes.iter().any(|n| n.id == id) {
            self.notes.retain(|n| n.id != id);
            let sel = self.selected;
            self.filter();
            self.selected = sel.min(self.rows.len().saturating_sub(1));
        }
    }

    /// Delete on a notification row: it is dismissed. Returns its id.
    pub fn dismiss_selected(&mut self) -> Option<u32> {
        let Some(Row::Note(n)) = self.rows.get(self.selected) else { return None };
        let id = n.id;
        self.notes.retain(|n| n.id != id);
        let sel = self.selected;
        self.filter();
        self.selected = sel.min(self.rows.len().saturating_sub(1));
        Some(id)
    }

    /// The first row seen: where the list was scrolled to, moved just enough that the selected row is seen.
    pub fn view(&self) -> usize {
        let t = self.top.min(self.rows.len().saturating_sub(SHOWN));
        if self.selected < t {
            self.selected
        } else if self.selected >= t + SHOWN {
            self.selected + 1 - SHOWN
        } else {
            t
        }
    }

    /// The wheel: the list moves by `d` rows, and the selection stays among the rows seen.
    pub fn scroll(&mut self, d: i32) {
        let last = self.rows.len().saturating_sub(SHOWN) as i32;
        self.top = (self.view() as i32 + d).clamp(0, last.max(0)) as usize;
        let seen_last = (self.top + SHOWN).min(self.rows.len()).saturating_sub(1);
        self.selected = self.selected.clamp(self.top, seen_last.max(self.top));
    }

    pub fn move_sel(&mut self, d: i32) {
        match self.rows.get_mut(self.selected) {
            Some(Row::Chat(c)) => c.sure = false,
            Some(Row::Power(_, sure)) => *sure = false,
            Some(Row::Net(n)) => n.sure = false,
            Some(Row::Device(d)) => d.sure = false,
            Some(Row::Remove(_, sure)) => *sure = false,
            _ => {}
        }
        if !self.rows.is_empty() {
            let n = self.rows.len() as i32;
            self.selected = ((self.selected as i32 + d).clamp(0, n - 1)) as usize;
        }
        self.top = self.view();
    }
}

impl Desk {
    pub fn toggle_launcher(&mut self) {
        if self.launcher.take().is_some() {
            // closing the drive line quiets AXEL too
            self.voice.hush();
        } else {
            self.switcher = None;
            self.calendar = None;
            // always the apps: AXEL's conversation is his own (his light, or the question just asked)
            let mut l = Launcher::open(&self.notes);
            crate::hints::drive_line_used();
            self.unread = 0;
            l.filter();
            self.launcher = Some(l);
            self.axel_warm();
            self.chrome.launcher_at = std::time::Instant::now();
        }
        self.needs_redraw = true;
    }

    /// Start an app by (part of) its name: AXEL's "open firefox".
    pub fn launch_by_name(&mut self, name: &str) {
        let mut l = Launcher::open(&[]);
        l.query = name.to_string();
        l.filter();
        if let Some(i) = l.rows.iter().position(|r| matches!(r, Row::App(_))) {
            l.selected = i;
            self.launcher = Some(l);
            self.launch_selected();
        }
    }

    pub fn close_launcher(&mut self) {
        self.launcher = None;
        self.voice.hush();
        self.needs_redraw = true;
    }

    /// Delete on the selected row.
    pub fn launcher_delete(&mut self) {
        let Some(l) = self.launcher.as_mut() else { return };
        self.needs_redraw = true;
        if l.claude.is_some() {
            if let Some(c) = l.delete_chat() {
                self.trash_chat(&c);
            }
        } else if l.radio.is_some() {
            match l.delete_radio() {
                Some(Row::Net(n)) => self.forget_net(n),
                Some(Row::Device(d)) => self.forget_device(d),
                _ => {}
            }
        } else if let Some(id) = l.dismiss_selected() {
            self.note_closed(id, 2);
        }
    }

    /// Enter on the selected row.
    pub fn launch_selected(&mut self) {
        let Some(l) = self.launcher.take() else { return };
        self.needs_redraw = true;
        match l.rows.get(l.selected).cloned() {
            Some(Row::App(app)) => {
                tracing::info!("launch {} ({})", app.name, app.exec);
                if app.name == "Claude Code" {
                    return self.open_claude();
                }
                if app.terminal {
                    let term = self.terminal_cmd();
                    self.spawn_shell(&format!("{term} -e {}", app.exec));
                } else {
                    self.spawn_shell(&app.exec);
                }
                // (until its window comes: on a slow PC or the live USB that can take a while)
                self.say_for(&format!("Starting {}\u{2026}", app.name), Duration::from_secs(30), None);
            }
            Some(Row::Answer(a)) => self.say(&format!("{} = {a}", l.query.trim())),
            // the store's best guess, never asked for by "get": one Enter too many must not install it
            Some(Row::Get(e, false)) => {
                let name = e.name.clone();
                let mut l = l;
                if let Some(Row::Get(_, sure)) = l.rows.get_mut(l.selected) {
                    *sure = true;
                }
                self.launcher = Some(l);
                self.say(&format!("Enter again: gets {name}"));
            }
            Some(Row::Get(e, true)) => self.store_do(e, false),
            Some(Row::Remove(_, false)) => {
                let mut l = l;
                if let Some(Row::Remove(_, sure)) = l.rows.get_mut(l.selected) {
                    *sure = true;
                }
                self.launcher = Some(l);
            }
            Some(Row::Remove(e, true)) => self.store_do(e, true),
            Some(Row::Axel(q)) => {
                if !self.ask_axel(&q) {
                    return;
                }
                // stay open for the answer, and for the next question
                let mut l = l;
                l.query.clear();
                l.axel_first = true;
                // the line is AXEL's now: his answer, and the next question
                l.axel_only = true;
                l.filter();
                self.launcher = Some(l);
            }
            Some(Row::Note(n)) => self.open_note(n.id),
            Some(Row::File(p)) => self.open_file(&p),
            Some(Row::Setting(i)) => self.open_settings(i),
            Some(Row::Shot) => {
                // (a moment for this list to be gone from the picture)
                let _ = self.loop_handle.insert_source(
                    smithay::reexports::calloop::timer::Timer::from_duration(Duration::from_millis(400)),
                    |_, _, state: &mut Desk| {
                        if !state.lock.on {
                            state.screenshot();
                        }
                        smithay::reexports::calloop::timer::TimeoutAction::Drop
                    },
                );
            }
            Some(Row::Trip(t)) => {
                self.launcher = None;
                self.trip_start(&t);
            }
            Some(Row::Chat(c)) => self.open_chat(&c),
            Some(Row::NewChat) => self.new_chat(),
            Some(Row::Bind(k, cmd)) => self.set_bind(k, cmd),
            Some(Row::Dnd(on)) => {
                self.config.dnd = !on;
                self.config.save();
                let mut l = l;
                l.messages = Some(!on);
                let sel = l.selected;
                l.filter();
                l.selected = sel.min(l.rows.len().saturating_sub(1));
                self.launcher = Some(l);
                let key = if self.mod_super { "Super" } else { "Alt" };
                self.say(&if !on { format!("Do not disturb: messages wait quietly in {key} + M") } else { "Messages show again as they come".into() });
            }
            Some(Row::ClearAll(_)) => {
                let ids: Vec<u32> = self.notes.iter().map(|n| n.id).collect();
                for id in ids {
                    self.note_closed(id, 2);
                }
                self.say("Messages cleared");
            }
            Some(Row::Radio(r)) => self.open_radio(r),
            Some(Row::Join(n, true)) => {
                let password = l.query.clone();
                self.open_radio(Radio::Wifi);
                self.join_with(n, password);
            }
            Some(Row::Show(on)) => {
                let mut l = l;
                l.show = !on;
                let sel = l.selected;
                l.filter();
                l.selected = sel;
                self.launcher = Some(l);
            }
            // the list stays open: what happens shows in it
            Some(Row::Quiet(_)) | Some(Row::Join(..)) => self.launcher = Some(l),
            Some(Row::Switch(r, on)) => {
                self.launcher = Some(l);
                self.radio_switch(r, on);
            }
            Some(Row::Device(d)) => {
                let mut l = l;
                l.search_done();
                self.launcher = Some(l);
                self.device_chosen(d);
            }
            Some(Row::Pair(p, yes)) => {
                let mut l = l;
                l.pairing = None;
                l.filter();
                self.launcher = Some(l);
                self.pair_answer(p, yes);
            }
            Some(Row::Net(n)) => {
                let mut l = l;
                l.search_done();
                self.launcher = Some(l);
                self.net_chosen(n);
            }
            Some(Row::Weather(w)) => {
                self.say(if w.is_empty() { "The road has its own weather" } else { "Looking outside" });
                self.config.weather = w;
                self.config.save();
                self.weather.changed();
            }
            Some(Row::Mode(m, _)) => self.mode_chosen(m),
            Some(Row::Journey) => {
                self.journey();
            }
            Some(Row::Modes) => {
                if !self.toggle_modes() {
                    self.say("This PC has no power modes to choose");
                }
            }
            Some(Row::Power(p, sure)) => {
                if p.closes_apps() && !sure {
                    let mut l = l;
                    // only one of them waits for the second time
                    for (i, r) in l.rows.iter_mut().enumerate() {
                        if let Row::Power(_, s) = r {
                            *s = i == l.selected;
                        }
                    }
                    self.launcher = Some(l);
                    return;
                }
                self.power(p)
            }
            None => {}
        }
    }

    /// A message in the drive line, with an amber pulse of the light. No popups, ever.
    pub fn say(&mut self, text: &str) {
        self.say_for(text, crate::cockpit::MESSAGE_FOR, None);
    }

    /// A message for `dur`; `note` is the notification it shows, if it is one.
    pub fn say_for(&mut self, text: &str, dur: Duration, note: Option<u32>) {
        let until = std::time::Instant::now() + dur;
        self.message = Some(crate::state::Message { text: text.to_string(), until, note });
        self.chrome.notify();
        self.chrome.message_until = until;
        self.needs_redraw = true;
        // one more frame when it fades
        let _ = self.loop_handle.insert_source(
            smithay::reexports::calloop::timer::Timer::from_duration(dur + Duration::from_millis(50)),
            |_, _, state| {
                state.needs_redraw = true;
                smithay::reexports::calloop::timer::TimeoutAction::Drop
            },
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn axels_light_asks_only_axel() {
        let mut l = Launcher { axel_only: true, ..Default::default() };
        l.filter();
        assert!(l.rows.is_empty());
        assert!(l.prompt().starts_with("Ask AXEL"));
        "firefox".chars().for_each(|c| l.type_char(c));
        assert!(matches!(l.rows.as_slice(), [Row::Axel(q)] if q == "firefox"));
    }

    #[test]
    fn the_list_scrolls_with_the_selection() {
        let mut l = Launcher { rows: (0..20).map(|i| Row::Answer(i.to_string())).collect(), ..Default::default() };
        assert_eq!(l.view(), 0);
        l.move_sel(SHOWN as i32); // past the last row seen: the list follows
        assert_eq!((l.selected, l.view()), (SHOWN, 1));
        l.move_sel(-1);
        assert_eq!((l.selected, l.view()), (SHOWN - 1, 1));
        l.scroll(100); // the wheel: as far as it goes, the selection comes along
        assert_eq!((l.view(), l.selected), (20 - SHOWN, 20 - SHOWN));
        l.scroll(-3);
        assert_eq!(l.view(), 20 - SHOWN - 3);
        assert!(l.selected < l.view() + SHOWN);
        l.move_sel(-9999);
        assert_eq!((l.selected, l.view()), (0, 0));
        // fewer rows than fit: nothing moves
        let mut few = Launcher { rows: (0..3).map(|i| Row::Answer(i.to_string())).collect(), ..Default::default() };
        few.scroll(5);
        assert_eq!((few.view(), few.selected), (0, 0));
    }

    use super::*;

    #[test]
    fn parses_desktop_entry() {
        let a = parse("[Desktop Entry]\nType=Application\nName=Foo Bar\nExec=foo --new %U\nKeywords=baz;qux;\n[Desktop Action x]\nName=Other\n").unwrap();
        assert_eq!(a.name, "Foo Bar");
        assert_eq!(a.exec, "foo --new");
        assert!(a.words.contains("qux"));
        assert!(parse("[Desktop Entry]\nType=Application\nName=X\nExec=x\nNoDisplay=true\n").is_none());
    }

    #[test]
    fn open_an_app() {
        let app = |name: &str| App { name: name.into(), icon: String::new(), exec: name.into(), terminal: false, words: String::new() };
        let rows = |q: &str| {
            let mut l = Launcher { query: q.into(), apps: vec![app("Glyde Music"), app("Glyde Notes")], ..Default::default() };
            l.filter();
            l.rows
        };
        assert!(matches!(&rows("open notes")[0], Row::App(a) if a.name == "Glyde Notes"));
        assert!(matches!(&rows("start Glyde music")[0], Row::App(a) if a.name == "Glyde Music"));
        // a sentence: AXEL first, and once
        let r = rows("what shall we eat tonight");
        assert!(matches!(&r[0], Row::Axel(_)));
        assert_eq!(r.iter().filter(|r| matches!(r, Row::Axel(_))).count(), 1);
        // the store's guesses need a second Enter
        assert!(!rows("opennotes").iter().any(|r| matches!(r, Row::Get(_, true))));
        assert_eq!((opened("open notes"), opened("opening hours"), opened("open")), (Some("notes"), None, None));
    }

    #[test]
    fn apps_by_name() {
        let app = |name: &str, exec: &str, terminal| App { name: name.into(), icon: String::new(), exec: exec.into(), terminal, words: String::new() };
        let apps = [
            app("Glyde Music", "glyde-music", false),
            app("Glyde Notes", "glyde-notes", false),
            app("Chess", "flatpak run org.gnome.Chess", false),
            app("Notes in text", "textnotes", true),
        ];
        assert_eq!(command_for(&apps, "notes").as_deref(), Some("glyde-notes"));
        assert_eq!(command_for(&apps, "Glyde Music").as_deref(), Some("glyde-music"));
        assert_eq!(command_for(&apps, "chess").as_deref(), Some("flatpak run org.gnome.Chess"));
        assert_eq!(command_for(&apps, "otes"), None);
        assert_eq!(command_for(&apps, "spotify"), None);
    }

    #[test]
    fn quick_math() {
        assert_eq!(calculate("2*21").as_deref(), Some("42"));
        assert_eq!(calculate("(1+2)^2 / 4").as_deref(), Some("2.25"));
        assert_eq!(calculate("-3 + 10").as_deref(), Some("7"));
        assert_eq!(calculate("1,5*2").as_deref(), Some("3"));
        assert_eq!(calculate("firefox"), None);
        assert_eq!(calculate("42"), None);
        assert_eq!(calculate("2*"), None);
    }
}

#[cfg(test)]
mod word_tests {
    #[test]
    fn words_lead_to_their_page() {
        use crate::settings::SECTIONS;
        for (w, page) in [("update", "Update"), ("display", "Display"), ("keyboard", "Keys"), ("about", "About"), ("volume", "Sound"), ("accent", "Look")] {
            assert_eq!(SECTIONS[super::setting_for(w).unwrap()], page);
        }
    }
}
