//! Glyde's store: apps to get. From Flathub (no password, each app in its own sandbox) and from
//! Arch's own repositories (the password). Read from the catalogs those keep on the disk
//! (AppStream: flatpak's for Flathub, archlinux-appstream-data for Arch), made into a small index,
//! ~/.cache/glyde/store.json, which the Glyde Store app reads too (`glyde store-index` writes it).
//!
//! The drive line: "get <words>" or "install <words>" shows apps to get; a line that names no app
//! of the PC shows the best two too. "remove <words>" shows the ones got from the store.

use std::{
    collections::HashSet,
    io::BufRead,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::SystemTime,
};

use serde::{Deserialize, Serialize};
use smithay::reexports::calloop::channel::{self, Event};

use crate::Desk;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Flathub,
    Arch,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Flathub => "Flathub",
            Source::Arch => "Arch",
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Entry {
    /// Flathub: the flatpak's id (org.gimp.GIMP); Arch: the package (gimp)
    pub id: String,
    pub name: String,
    pub summary: String,
    /// the description, paragraphs split by a blank line, list items with "• "
    pub about: String,
    pub source: Option<Source>,
    /// a picture file (png; Arch's are jxl), or "" for none
    pub icon: String,
    /// the icon theme's name for it, when there is one (Arch)
    pub stock: String,
    pub cats: Vec<String>,
    /// lowercased: summary, keywords, categories (for matching)
    pub words: String,
    pub web: String,
    pub dev: String,
    pub license: String,
    /// screenshots' web addresses (a size for the page)
    pub shots: Vec<String>,
}

impl Entry {
    pub fn from(&self) -> Source {
        self.source.unwrap_or(Source::Flathub)
    }
}

/// Apps people come for: first in the Store app, and ahead in a search.
pub const FEATURED: &[&str] = &[
    "org.mozilla.firefox",
    "com.google.Chrome",
    "com.spotify.Client",
    "com.discordapp.Discord",
    "com.valvesoftware.Steam",
    "org.videolan.VLC",
    "org.gimp.GIMP",
    "org.libreoffice.LibreOffice",
    "com.obsproject.Studio",
    "org.blender.Blender",
    "org.inkscape.Inkscape",
    "org.kde.kdenlive",
    "com.visualstudio.code",
    "org.telegram.desktop",
    "org.signal.Signal",
    "com.slack.Slack",
    "us.zoom.Zoom",
    "org.audacityteam.Audacity",
    "org.kde.krita",
    "md.obsidian.Obsidian",
    "org.chromium.Chromium",
    "com.brave.Browser",
    "org.qbittorrent.qBittorrent",
    "net.lutris.Lutris",
    "com.heroicgameslauncher.hgl",
    "org.darktable.Darktable",
    "org.shotcut.Shotcut",
    "com.bitwarden.desktop",
    "org.onlyoffice.desktopeditors",
    "io.github.flattool.Warehouse",
];

fn flathub_dirs() -> Vec<PathBuf> {
    let mut d = Vec::new();
    if let Some(h) = std::env::var_os("HOME") {
        d.push(PathBuf::from(h).join(".local/share/flatpak/appstream/flathub/x86_64/active"));
    }
    d.push("/var/lib/flatpak/appstream/flathub/x86_64/active".into());
    d
}

const ARCH: &str = "/usr/share/swcatalog";

/// The catalogs there are, and when they last changed.
fn catalogs() -> Vec<(PathBuf, Source, PathBuf)> {
    let mut c = Vec::new();
    // the user's own Flathub catalog, else the system's
    if let Some(d) = flathub_dirs().into_iter().find(|d| d.join("appstream.xml.gz").is_file()) {
        c.push((d.join("appstream.xml.gz"), Source::Flathub, d.join("icons")));
    }
    for repo in ["core", "extra", "multilib"] {
        let p = PathBuf::from(format!("{ARCH}/xml/{repo}.xml.gz"));
        if p.is_file() {
            c.push((p, Source::Arch, PathBuf::from(format!("{ARCH}/icons/archlinux-arch-{repo}"))));
        }
    }
    c
}

fn modified(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

pub fn index_path() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("glyde/store.json")
}

fn attr(e: &quick_xml::events::BytesStart, key: &[u8]) -> Option<String> {
    e.attributes().flatten().find(|a| a.key.as_ref() == key).map(|a| String::from_utf8_lossy(&a.value).into_owned())
}

/// Every desktop app of one catalog.
fn read_catalog(path: &Path, source: Source, icons: &Path) -> Vec<Entry> {
    use quick_xml::events::Event as X;
    let Ok(file) = std::fs::File::open(path) else { return Vec::new() };
    let mut r = quick_xml::Reader::from_reader(std::io::BufReader::new(flate2::read::GzDecoder::new(file)));
    let mut buf = Vec::new();
    let mut out = Vec::new();
    // names of the open elements inside the component; a translated one (xml:lang) is skipped whole
    // (the app's own description is the component's; the releases' have theirs deeper)
    let mut path_: Vec<String> = Vec::new();
    let mut skip_from: Option<usize> = None;
    let mut cur: Option<Entry> = None;
    let mut text = String::new();
    let (mut icon_size, mut pkg, mut bundle, mut shot_w) = (0u32, String::new(), String::new(), 0u32);
    let mut keywords = String::new();
    let mut para = String::new();
    let mut in_shot = false;
    loop {
        let ev = match r.read_event_into(&mut buf) {
            Ok(X::Eof) | Err(_) => break,
            Ok(ev) => ev,
        };
        match ev {
            X::Start(e) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if name == "component" {
                    let t = attr(&e, b"type").unwrap_or_default();
                    cur = (t == "desktop-application" || t == "desktop").then(|| Entry { source: Some(source), ..Default::default() });
                    path_.clear();
                    skip_from = None;
                    (icon_size, shot_w, in_shot) = (0, 0, false);
                    pkg.clear();
                    bundle.clear();
                    keywords.clear();
                    para.clear();
                    buf.clear();
                    continue;
                }
                if cur.is_none() {
                    buf.clear();
                    continue;
                }
                path_.push(name.clone());
                if skip_from.is_none() && attr(&e, b"xml:lang").is_some_and(|l| l != "en" && l != "en_US" && l != "C") {
                    skip_from = Some(path_.len());
                }
                if skip_from.is_none() {
                    match name.as_str() {
                        "icon" => {
                            let kind = attr(&e, b"type").unwrap_or_default();
                            let w: u32 = attr(&e, b"width").and_then(|w| w.parse().ok()).unwrap_or(0);
                            // a stock name is kept apart; a cached picture: the one closest to 128
                            icon_size = if kind == "stock" { 1 } else if kind == "cached" && w <= 128 && w > 1 { w } else { 0 };
                        }
                        "screenshot" => in_shot = true,
                        "image" => shot_w = if attr(&e, b"type").as_deref() == Some("thumbnail") { attr(&e, b"width").and_then(|w| w.parse().ok()).unwrap_or(0) } else { 0 },
                        "url" => icon_size = if attr(&e, b"type").as_deref() == Some("homepage") { 2 } else { 0 },
                        _ => {}
                    }
                }
                text.clear();
            }
            X::Empty(_) => {}
            X::Text(t) => {
                if cur.is_some() && skip_from.is_none() {
                    let s = t.decode().map(|s| s.into_owned()).unwrap_or_default();
                    text.push_str(&s);
                    if path_.first().is_some_and(|p| p == "description") {
                        para.push_str(&s);
                    }
                }
            }
            X::GeneralRef(g) => {
                if cur.is_some() && skip_from.is_none() {
                    let r: &[u8] = g.as_ref();
                    let s = match r {
                        b"amp" => "&",
                        b"lt" => "<",
                        b"gt" => ">",
                        b"quot" => "\"",
                        b"apos" => "'",
                        _ => "",
                    };
                    text.push_str(s);
                    if path_.first().is_some_and(|p| p == "description") {
                        para.push_str(s);
                    }
                }
            }
            X::End(e) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if name == "component" {
                    if let Some(mut c) = cur.take() {
                        if source == Source::Flathub {
                            // "app/org.gimp.GIMP/x86_64/stable"
                            if let Some(id) = bundle.split('/').nth(1) {
                                c.id = id.to_string();
                            }
                        } else {
                            c.id = std::mem::take(&mut pkg);
                        }
                        c.about = c.about.trim().to_string();
                        c.words = format!("{} {} {}", c.summary, keywords, c.cats.join(" ")).to_lowercase();
                        if !c.id.is_empty() && !c.name.is_empty() {
                            out.push(c);
                        }
                    }
                    path_.clear();
                    buf.clear();
                    continue;
                }
                let Some(c) = cur.as_mut() else {
                    buf.clear();
                    continue;
                };
                let depth = path_.len();
                let parent = depth.checked_sub(2).and_then(|i| path_.get(i)).map(String::as_str);
                if skip_from.is_none() {
                    let t = text.trim();
                    match (name.as_str(), parent) {
                        ("name", None) if c.name.is_empty() => c.name = t.to_string(),
                        ("name", Some("developer")) => c.dev = t.to_string(),
                        ("developer_name", None) if c.dev.is_empty() => c.dev = t.to_string(),
                        ("summary", None) if c.summary.is_empty() => c.summary = t.to_string(),
                        ("project_license", None) => c.license = t.to_string(),
                        ("pkgname", None) => pkg = t.to_string(),
                        ("bundle", None) => bundle = t.to_string(),
                        ("category", Some("categories")) => c.cats.push(t.to_string()),
                        ("keyword", Some("keywords")) => {
                            keywords.push_str(t);
                            keywords.push(' ');
                        }
                        ("url", None) if icon_size == 2 => c.web = t.to_string(),
                        ("icon", None) if icon_size == 1 => c.stock = t.to_string(),
                        ("icon", None) if icon_size > 1 => {
                            let size = format!("{icon_size}x{icon_size}");
                            let p = icons.join(&size).join(t);
                            if p.is_file() && icon_size >= c.icon.split('/').rev().nth(1).and_then(|s| s.split('x').next()?.parse().ok()).unwrap_or(0) {
                                c.icon = p.to_string_lossy().into_owned();
                            }
                        }
                        ("image", Some("screenshot")) if in_shot && shot_w >= 600 && shot_w <= 1100 && c.shots.len() < 4 => {
                            // one size of each screenshot
                            c.shots.push(t.to_string());
                            in_shot = false;
                        }
                        ("p", _) | ("li", _) if path_.first().is_some_and(|p| p == "description") => {
                            let p = para.split_whitespace().collect::<Vec<_>>().join(" ");
                            if !p.is_empty() && c.about.len() < 1500 {
                                if name == "li" {
                                    c.about.push_str(&format!("\u{2022} {p}\n"));
                                } else {
                                    // (a blank line after a list too)
                                    if c.about.ends_with('\n') && !c.about.ends_with("\n\n") {
                                        c.about.push('\n');
                                    }
                                    c.about.push_str(&format!("{p}\n\n"));
                                }
                            }
                            para.clear();
                        }
                        _ => {}
                    }
                }
                if name == "screenshot" {
                    in_shot = false;
                }
                if skip_from.is_some_and(|s| s >= depth) {
                    skip_from = None;
                    if path_.first().is_some_and(|p| p == "description") {
                        para.clear();
                    }
                }
                path_.pop();
                text.clear();
            }
            _ => {}
        }
        buf.clear();
    }
    out
}

/// Every app in every catalog: Flathub's first, an Arch app of the same name left out.
pub fn build() -> Vec<Entry> {
    let mut all = Vec::new();
    for (p, s, icons) in catalogs() {
        all.extend(read_catalog(&p, s, &icons));
    }
    let mut names = HashSet::new();
    let mut ids = HashSet::new();
    all.retain(|e| names.insert(e.name.to_lowercase()) && ids.insert(e.id.clone()));
    all.sort_by_key(|e| e.name.to_lowercase());
    all
}

/// The index, from the cache when no catalog is newer, else made again (and kept).
pub fn load() -> Vec<Entry> {
    let cache = index_path();
    let fresh = modified(&cache).is_some_and(|t| catalogs().iter().all(|(p, ..)| modified(p).is_some_and(|m| m <= t)));
    if fresh {
        if let Some(v) = std::fs::read(&cache).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
            return v;
        }
    }
    let v = build();
    if let Some(d) = cache.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = cache.with_extension("json.part");
    if serde_json::to_vec(&v).ok().is_some_and(|b| std::fs::write(&tmp, b).is_ok()) {
        let _ = std::fs::rename(&tmp, &cache);
    }
    v
}

#[derive(Default)]
struct Known {
    apps: Vec<Entry>,
    /// flatpaks installed (the user's and the system's), and Arch packages
    flatpaks: HashSet<String>,
    packages: HashSet<String>,
}

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
static LOADING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// rings when the catalog (or what is installed) was read: the drive line looks again
static READ: std::sync::OnceLock<smithay::reexports::calloop::ping::Ping> = std::sync::OnceLock::new();

pub fn init(handle: &smithay::reexports::calloop::LoopHandle<'static, Desk>) {
    let (ping, source) = smithay::reexports::calloop::ping::make_ping().expect("ping");
    let _ = handle.insert_source(source, |_, _, state: &mut Desk| {
        if let Some(l) = state.launcher.as_mut() {
            l.refilter();
            state.needs_redraw = true;
        }
    });
    let _ = READ.set(ping);
}

fn lines_of(cmd: &str, args: &[&str]) -> HashSet<String> {
    Command::new(cmd)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
        .unwrap_or_default()
}

fn installed() -> (HashSet<String>, HashSet<String>) {
    let f = if crate::state::which("flatpak") { lines_of("flatpak", &["list", "--app", "--columns=application"]) } else { HashSet::new() };
    let p = if crate::state::which("pacman") { lines_of("pacman", &["-Qq"]) } else { HashSet::new() };
    (f, p)
}

/// Read (again) in a thread: the catalog the first time, what is installed each time.
pub fn warm() {
    if LOADING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let have = KNOWN.lock().ok().is_some_and(|k| k.is_some());
        let apps = if have { None } else { Some(load()) };
        let (flatpaks, packages) = installed();
        if let Ok(mut k) = KNOWN.lock() {
            let apps = apps.unwrap_or_else(|| k.take().map(|k| k.apps).unwrap_or_default());
            *k = Some(Known { apps, flatpaks, packages });
        }
        LOADING.store(false, std::sync::atomic::Ordering::SeqCst);
        if let Some(p) = READ.get() {
            p.ping();
        }
    });
}

fn is_installed(k: &Known, e: &Entry) -> bool {
    match e.from() {
        Source::Flathub => k.flatpaks.contains(&e.id),
        Source::Arch => k.packages.contains(&e.id),
    }
}

/// How well an entry fits the words typed (lower is better), or None.
fn score(e: &Entry, q: &str) -> Option<u8> {
    let name = e.name.to_lowercase();
    let s = if name == q || e.id.eq_ignore_ascii_case(q) {
        0
    } else if name.starts_with(q) {
        1
    } else if name.split_whitespace().any(|w| w.starts_with(q)) {
        2
    } else if name.contains(q) {
        3
    } else if q.split_whitespace().all(|w| name.contains(w) || e.words.contains(w)) {
        4
    } else {
        return None;
    };
    Some(s)
}

fn rank(e: &Entry) -> usize {
    FEATURED.iter().position(|f| *f == e.id).unwrap_or(FEATURED.len())
}

/// Apps to get for these words: not installed, and not one of `have` (the PC's apps by name).
pub fn search(q: &str, max: usize, have: &[String]) -> Vec<Entry> {
    let q = q.trim().to_lowercase();
    if q.chars().count() < 2 {
        return Vec::new();
    }
    let Ok(k) = KNOWN.lock() else { return Vec::new() };
    let Some(k) = k.as_ref() else { return Vec::new() };
    let mut hits: Vec<(u8, usize, &Entry)> = k
        .apps
        .iter()
        .filter(|e| !is_installed(k, e) && !have.iter().any(|h| h.eq_ignore_ascii_case(&e.name)))
        .filter_map(|e| Some((score(e, &q)?, rank(e), e)))
        .collect();
    // Flathub's before Arch's when they fit as well (no password, and the app's own makers)
    hits.sort_by_key(|(s, r, e)| (*s, *r, e.from() != Source::Flathub, e.name.len()));
    hits.into_iter().take(max).map(|(.., e)| e.clone()).collect()
}

/// Apps got from the store that fit the words (all of them for none).
pub fn search_installed(q: &str, max: usize) -> Vec<Entry> {
    let q = q.trim().to_lowercase();
    let Ok(k) = KNOWN.lock() else { return Vec::new() };
    let Some(k) = k.as_ref() else { return Vec::new() };
    let mut hits: Vec<(u8, &Entry)> = k
        .apps
        .iter()
        // Arch: only what the user would call an app (a package of the catalog), never the system
        .filter(|e| is_installed(k, e))
        .filter_map(|e| Some((if q.is_empty() { 0 } else { score(e, &q)? }, e)))
        .collect();
    hits.sort_by_key(|(s, e)| (*s, e.name.to_lowercase()));
    hits.into_iter().take(max).map(|(_, e)| e.clone()).collect()
}

/// The entry with this name or id (for AXEL's "get <app>").
pub fn find(what: &str) -> Option<Entry> {
    let w = what.trim().to_lowercase();
    let k = KNOWN.lock().ok()?;
    let k = k.as_ref()?;
    let mut hits: Vec<(u8, usize, &Entry)> = k.apps.iter().filter_map(|e| Some((score(e, &w).filter(|s| *s <= 2)?, rank(e), e))).collect();
    hits.sort_by_key(|(s, r, e)| (*s, *r, e.from() != Source::Flathub));
    hits.first().map(|(.., e)| (*e).clone())
}

/// What the line asks of the store: ("get", words) or ("remove", words).
pub fn asked(line: &str) -> Option<(bool, &str)> {
    let t = line.trim_start();
    for (w, get) in [("get ", true), ("install ", true), ("remove ", false), ("uninstall ", false)] {
        if t.len() >= w.len() && t[..w.len()].eq_ignore_ascii_case(w) {
            return Some((get, t[w.len()..].trim()));
        }
    }
    None
}

pub const FLATHUB_REPO: &str = "https://dl.flathub.org/repo/flathub.flatpakrepo";

/// The command that gets (or removes) it; Arch's asks for the password (pkexec).
fn command(e: &Entry, remove: bool) -> Command {
    let mut c;
    match (e.from(), remove) {
        (Source::Flathub, false) => {
            // (a new PC may have Flathub only for the whole system: the user's own first)
            c = Command::new("sh");
            c.args(["-c", "flatpak remote-add --user --if-not-exists flathub \"$1\" && exec flatpak install --user --noninteractive -y flathub \"$2\"", "sh", FLATHUB_REPO, &e.id]);
        }
        (Source::Flathub, true) => {
            c = Command::new("flatpak");
            // the user's own, or else the system's (flatpak asks polkit then)
            let user = lines_of("flatpak", &["list", "--user", "--app", "--columns=application"]).contains(&e.id);
            c.args(["uninstall", if user { "--user" } else { "--system" }, "--noninteractive", "-y", &e.id]);
        }
        (Source::Arch, false) => {
            c = Command::new("pkexec");
            c.args(["pacman", "-S", "--needed", "--noconfirm", &e.id]);
        }
        (Source::Arch, true) => {
            // only the app itself: what else it brought stays (it may be needed)
            c = Command::new("pkexec");
            c.args(["pacman", "-R", "--noconfirm", &e.id]);
        }
    }
    c
}

/// What a line of flatpak's or pacman's output (not in a terminal: no percentages) says is
/// being done: "what it runs on", "the app itself", "2 of 5".
pub fn step(line: &str) -> Option<String> {
    let l = line.trim();
    // flatpak: "Installing runtime/org.gnome.Platform/x86_64/49", "Uninstalling app/..."
    for verb in ["Installing ", "Uninstalling ", "Updating "] {
        if let Some(r) = l.strip_prefix(verb) {
            return Some(if r.starts_with("app/") && !r.contains(".Locale/") { "the app itself".into() } else { "what it runs on".into() });
        }
    }
    // pacman: "(2/5) installing gimp", ":: Retrieving packages..."
    if let Some(rest) = l.strip_prefix('(') {
        let (n, after) = rest.split_once(')')?;
        let (a, b) = n.split_once('/')?;
        if a.trim().parse::<u32>().is_ok() && b.trim().parse::<u32>().is_ok() && after.trim_start().starts_with(|c: char| c.is_ascii_lowercase()) {
            return Some(format!("{} of {}", a.trim(), b.trim()));
        }
    }
    l.starts_with(":: Retrieving").then(|| "downloading".into())
}

/// A store job going on.
#[derive(Clone, Debug)]
pub struct Job {
    pub entry: Entry,
    pub remove: bool,
    pub step: Option<String>,
}

enum Said {
    Progress(String, String),
    Done(String, Result<(), String>),
}

impl Desk {
    /// Get (or remove) an app: in a thread, its progress in the drive line's message.
    pub fn store_do(&mut self, e: Entry, remove: bool) {
        if self.store_jobs.iter().any(|j| j.entry.id == e.id) {
            return self.say(&format!("{} is on its way already", e.name));
        }
        if e.from() == Source::Flathub && !crate::state::which("flatpak") {
            return self.say("Flathub's apps need flatpak: install the package flatpak");
        }
        let verb = if remove { "Removing" } else { "Getting" };
        self.say_for(&format!("{verb} {} from {}\u{2026}", e.name, e.from().name()), std::time::Duration::from_secs(600), None);
        tracing::info!("store: {} {} ({:?})", if remove { "remove" } else { "get" }, e.id, e.from());
        self.store_jobs.push(Job { entry: e.clone(), remove, step: None });
        let (tx, rx) = channel::channel();
        let _ = self.loop_handle.insert_source(rx, move |event, _, state: &mut Desk| {
            let Event::Msg(said) = event else { return };
            state.store_said(said, remove);
        });
        std::thread::spawn(move || {
            let mut c = command(&e, remove);
            c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
            let result = match c.spawn() {
                Err(err) => Err(err.to_string()),
                Ok(mut child) => {
                    let err = child.stderr.take().map(|s| {
                        std::thread::spawn(move || {
                            let mut v = Vec::new();
                            let _ = std::io::Read::read_to_end(&mut std::io::BufReader::new(s), &mut v);
                            String::from_utf8_lossy(&v).into_owned()
                        })
                    });
                    if let Some(out) = child.stdout.take() {
                        let mut last = None;
                        for line in std::io::BufReader::new(out).lines() {
                            let Ok(line) = line else { break };
                            if let Some(s) = step(&line).filter(|s| Some(s) != last.as_ref()) {
                                last = Some(s.clone());
                                let _ = tx.send(Said::Progress(e.id.clone(), s));
                            }
                        }
                    }
                    let status = child.wait();
                    let err = err.and_then(|h| h.join().ok()).unwrap_or_default();
                    match status {
                        Ok(s) if s.success() => Ok(()),
                        // pkexec: 126 the password window was closed, 127 not allowed
                        Ok(s) if matches!(s.code(), Some(126 | 127)) && e.from() == Source::Arch => Err("no password given".into()),
                        Ok(_) => Err(err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("it failed").trim().to_string()),
                        Err(err) => Err(err.to_string()),
                    }
                }
            };
            let _ = tx.send(Said::Done(e.id.clone(), result));
        });
        self.needs_redraw = true;
    }

    fn store_said(&mut self, said: Said, remove: bool) {
        self.needs_redraw = true;
        match said {
            Said::Progress(id, step) => {
                let Some(j) = self.store_jobs.iter_mut().find(|j| j.entry.id == id) else { return };
                let text = format!("{} {}: {step}\u{2026}", if remove { "Removing" } else { "Getting" }, j.entry.name);
                j.step = Some(step);
                // until the next step, or the end
                self.say_for(&text, std::time::Duration::from_secs(600), None);
            }
            Said::Done(id, result) => {
                let Some(i) = self.store_jobs.iter().position(|j| j.entry.id == id) else { return };
                let j = self.store_jobs.remove(i);
                crate::launcher::refresh_apps();
                warm();
                let name = &j.entry.name;
                let text = match (result, remove) {
                    (Ok(()), false) => format!("{name} is ready: type its name here to start it"),
                    (Ok(()), true) => format!("{name} is removed"),
                    (Err(e), _) => {
                        tracing::warn!("store: {id}: {e}");
                        let what = if remove { "removed" } else { "got" };
                        format!("{name} could not be {what}: {e}")
                    }
                };
                self.say_for(&text, std::time::Duration::from_secs(8), None);
            }
        }
    }

    /// AXEL's "get <app>": the best fit for the name, got.
    pub fn store_get_named(&mut self, what: &str) -> bool {
        match find(what) {
            Some(e) => {
                self.store_do(e, false);
                true
            }
            None => false,
        }
    }
}

/// Flatpak's apps and their icons where the desktop looks for them: its exports first in
/// XDG_DATA_DIRS, as flatpak's login script would do (Glyde may not start from a login shell, and
/// flatpak may have come after the login). The apps started inherit it.
pub fn flatpak_env() {
    let cur = std::env::var("XDG_DATA_DIRS").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut dirs: Vec<String> = cur.split(':').filter(|d| !d.is_empty()).map(String::from).collect();
    let user = crate::state::data_home().join("flatpak/exports/share").to_string_lossy().into_owned();
    for d in ["/var/lib/flatpak/exports/share".to_string(), user] {
        if !dirs.iter().any(|x| x.trim_end_matches('/') == d) {
            dirs.insert(0, d);
        }
    }
    std::env::set_var("XDG_DATA_DIRS", dirs.join(":"));
}

/// `glyde store-index`: the index made (if it isn't fresh) and its file said.
pub fn index_command() -> i32 {
    let v = load();
    println!("{} ({} apps)", index_path().display(), v.len());
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress() {
        assert_eq!(step("Installing runtime/org.gnome.Platform/x86_64/49").as_deref(), Some("what it runs on"));
        assert_eq!(step("Installing app/org.xfce.mousepad/x86_64/stable").as_deref(), Some("the app itself"));
        assert_eq!(step("(2/5) installing gimp").as_deref(), Some("2 of 5"));
        assert_eq!(step("nothing"), None);
        assert_eq!(asked("Install gimp"), Some((true, "gimp")));
        assert_eq!(asked("remove  vlc "), Some((false, "vlc")));
        assert_eq!(asked("getaway"), None);
    }

    #[test]
    fn reads_a_catalog() {
        let xml = r#"<?xml version="1.0"?><components>
<component type="desktop-application"><id>org.x.Paint</id><name>Paint</name><name xml:lang="de">Malen</name>
<summary>Draw &amp; paint</summary><summary xml:lang="fi">Piirrä</summary>
<description><p>A <em>fine</em> painter.</p><p xml:lang="de">Ein Maler.</p><ul><li>Brushes</li></ul></description>
<categories><category>Graphics</category></categories><keywords><keyword>drawing</keyword></keywords>
<url type="homepage">https://x.org</url><developer><name>X People</name></developer>
<releases><release version="2"><description><p>Fixed a bug.</p></description></release></releases>
<bundle type="flatpak">app/org.x.Paint/x86_64/stable</bundle></component>
<component type="runtime"><id>org.x.Platform</id><name>Platform</name></component>
</components>"#;
        let dir = std::env::temp_dir().join(format!("glyde-store-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.xml.gz");
        let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(&p).unwrap(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, xml.as_bytes()).unwrap();
        gz.finish().unwrap();
        let v = read_catalog(&p, Source::Flathub, &dir);
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_dir(&dir);
        assert_eq!(v.len(), 1);
        let e = &v[0];
        assert_eq!((e.id.as_str(), e.name.as_str(), e.summary.as_str()), ("org.x.Paint", "Paint", "Draw & paint"));
        assert_eq!(e.about, "A fine painter.\n\n\u{2022} Brushes");
        assert_eq!((e.web.as_str(), e.dev.as_str()), ("https://x.org", "X People"));
        assert!(e.words.contains("drawing") && e.words.contains("graphics"));
        assert_eq!(score(e, "paint"), Some(0));
        assert_eq!(score(e, "drawing graphics"), Some(4));
    }
}
