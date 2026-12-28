//! Glyde as the login screen (`glyde --greeter`, run by greetd as its greeter): the road is
//! already driving, the drive line asks for the password, and once it's right the engine goes
//! off and greetd starts the session, whose car starts from the dark (a soft start, see
//! ignition). Nothing else works here: no apps, no terminal, no settings; only the power list
//! (restart, shut down, sleep). Who logs in and into which session: the tabs on the left
//! (a click, or Tab / Shift+Tab); the last ones are remembered.
//! greetd's side: a Unix socket ($GREETD_SOCK), each message a native-endian u32 length and JSON.

use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

use smithay::reexports::calloop::{
    channel::{self, Event, Sender},
    LoopHandle,
};

use crate::{
    cockpit::{Layout, Rect},
    text::{Face, Text},
    Desk,
};

static ON: AtomicBool = AtomicBool::new(false);

/// Is this Glyde the login screen?
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn asked() -> bool {
    std::env::args().nth(1).as_deref() == Some("--greeter")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    /// the .desktop file's name ("glyde"): XDG_SESSION_DESKTOP
    pub id: String,
    pub name: String,
    pub cmd: Vec<String>,
    pub desktops: String,
}

pub struct Greeter {
    /// (login name, name shown)
    pub users: Vec<(String, String)>,
    pub user: usize,
    pub sessions: Vec<Session>,
    pub session: usize,
    pub password: String,
    /// asking greetd: the line waits
    pub busy: bool,
    tx: Sender<Result<(), String>>,
}

#[derive(Clone, Copy, Debug)]
pub enum Key {
    Char(char),
    Back,
    Clear,
    Go,
    User(i32),
    Session(i32),
}

fn state_dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| "/var/lib/glyde-greeter".into())
}

/// People who can log in: uid 1000.., a shell that isn't nologin/false.
fn users_from(passwd: &str) -> Vec<(String, String)> {
    passwd
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            if f.len() < 7 {
                return None;
            }
            let uid: u32 = f[2].parse().ok()?;
            let shell = f[6];
            if !(1000..60000).contains(&uid) || shell.ends_with("nologin") || shell.ends_with("/false") {
                return None;
            }
            let full = f[4].split(',').next().unwrap_or("").trim();
            let shown = if full.is_empty() {
                let mut c = f[0].chars();
                c.next().map(|x| x.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
            } else {
                full.to_string()
            };
            Some((f[0].to_string(), shown))
        })
        .collect()
}

fn entry(text: &str, key: &str) -> Option<String> {
    let mut main = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            main = line == "[Desktop Entry]";
        } else if main {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == key {
                    return Some(v.trim().to_string()).filter(|v| !v.is_empty());
                }
            }
        }
    }
    None
}

/// The Wayland sessions installed, Glyde first.
fn sessions() -> Vec<Session> {
    let mut out: Vec<Session> = Vec::new();
    for dir in ["/usr/local/share/wayland-sessions", "/usr/share/wayland-sessions"] {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "desktop")).collect();
        files.sort();
        for p in files {
            let Ok(text) = std::fs::read_to_string(&p) else { continue };
            if entry(&text, "Hidden").as_deref() == Some("true") || entry(&text, "NoDisplay").as_deref() == Some("true") {
                continue;
            }
            let (Some(name), Some(exec)) = (entry(&text, "Name"), entry(&text, "Exec")) else { continue };
            let id = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if out.iter().any(|s| s.id == id) {
                continue;
            }
            let cmd = exec.split_whitespace().filter(|w| !(w.len() == 2 && w.starts_with('%'))).map(str::to_string).collect();
            let desktops = entry(&text, "DesktopNames").unwrap_or_else(|| name.clone()).replace(';', ":").trim_matches(':').to_string();
            out.push(Session { id, name, cmd, desktops });
        }
    }
    out.sort_by_key(|s| s.id != "glyde");
    out
}

// ---- greetd

fn talk(s: &mut UnixStream, req: serde_json::Value) -> std::io::Result<serde_json::Value> {
    let body = req.to_string();
    s.write_all(&(body.len() as u32).to_ne_bytes())?;
    s.write_all(body.as_bytes())?;
    let mut len = [0u8; 4];
    s.read_exact(&mut len)?;
    let mut buf = vec![0u8; u32::from_ne_bytes(len) as usize];
    s.read_exact(&mut buf)?;
    serde_json::from_slice(&buf).map_err(std::io::Error::other)
}

/// Log `user` in with `password` and start `session`: Ok, or what to say.
fn login(user: &str, password: &str, session: &Session) -> Result<(), String> {
    let sock = std::env::var("GREETD_SOCK").map_err(|_| "Not started by greetd".to_string())?;
    let mut s = UnixStream::connect(sock).map_err(|e| format!("greetd isn't answering: {e}"))?;
    let io = |e: std::io::Error| format!("greetd: {e}");
    let mut r = talk(&mut s, serde_json::json!({"type": "create_session", "username": user})).map_err(io)?;
    for _ in 0..8 {
        match r["type"].as_str().unwrap_or("") {
            "success" => break,
            "auth_message" => {
                let answer = match r["auth_message_type"].as_str().unwrap_or("") {
                    "secret" | "visible" => serde_json::json!(password),
                    _ => serde_json::Value::Null,
                };
                r = talk(&mut s, serde_json::json!({"type": "post_auth_message_response", "response": answer})).map_err(io)?;
            }
            _ => {
                let _ = talk(&mut s, serde_json::json!({"type": "cancel_session"}));
                return Err(match r["error_type"].as_str() {
                    Some("auth_error") => "Wrong password".into(),
                    _ => r["description"].as_str().unwrap_or("Couldn't log in").to_string(),
                });
            }
        }
    }
    if r["type"] != "success" {
        let _ = talk(&mut s, serde_json::json!({"type": "cancel_session"}));
        return Err("Couldn't log in".into());
    }
    let env = vec![
        "XDG_SESSION_TYPE=wayland".to_string(),
        format!("XDG_SESSION_DESKTOP={}", session.id),
        format!("XDG_CURRENT_DESKTOP={}", session.desktops),
        // (the session's car starts softly: it was already running here)
        "GLYDE_FROM_GREETER=1".to_string(),
    ];
    let r = talk(&mut s, serde_json::json!({"type": "start_session", "cmd": session.cmd, "env": env})).map_err(io)?;
    if r["type"] == "success" {
        Ok(())
    } else {
        let _ = talk(&mut s, serde_json::json!({"type": "cancel_session"}));
        Err(r["description"].as_str().unwrap_or("The session wouldn't start").to_string())
    }
}

pub fn init(handle: &LoopHandle<'static, Desk>) -> Option<Greeter> {
    if !asked() {
        return None;
    }
    ON.store(true, Ordering::Relaxed);
    let (tx, rx) = channel::channel::<Result<(), String>>();
    handle
        .insert_source(rx, |e, _, state: &mut Desk| {
            if let Event::Msg(r) = e {
                state.greeter_answer(r);
            }
        })
        .expect("greeter channel");
    let users = users_from(&std::fs::read_to_string("/etc/passwd").unwrap_or_default());
    let sessions = sessions();
    let last = std::fs::read_to_string(state_dir().join("last")).unwrap_or_default();
    let mut last = last.lines();
    let (lu, ls) = (last.next().unwrap_or(""), last.next().unwrap_or(""));
    let user = users.iter().position(|u| u.0 == lu).unwrap_or(0);
    let session = sessions.iter().position(|s| s.id == ls).unwrap_or(0);
    tracing::info!("greeter: {} people, sessions {:?}", users.len(), sessions.iter().map(|s| &s.id).collect::<Vec<_>>());
    Some(Greeter { users, user, sessions, session, password: String::new(), busy: false, tx })
}

impl Greeter {
    pub fn user_name(&self) -> &str {
        self.users.get(self.user).map(|u| u.1.as_str()).unwrap_or("")
    }
    pub fn session_name(&self) -> &str {
        self.sessions.get(self.session).map(|s| s.name.as_str()).unwrap_or("")
    }
}

/// The two tabs on the left of the dash: who, and which session.
pub fn tabs(text: &Text, l: &Layout, who: &str, session: &str) -> (Rect, Rect) {
    let y = l.dash.loc.y + 9;
    let w1 = 12 + 22 + 8 + text.width(who, 13.0, Face::Ui) + 14;
    let a = Rect::new((l.dash.loc.x + 10, y).into(), (w1, 34).into());
    let w2 = 14 + text.width(session, 12.0, Face::Ui) + 14 + 12;
    let b = Rect::new((a.loc.x + w1 + 6, y).into(), (w2, 34).into());
    (a, b)
}

impl Desk {
    pub fn greeter_key(&mut self, k: Key) {
        let Some(g) = self.greeter.as_mut() else { return };
        if g.busy {
            return;
        }
        match k {
            Key::Char(c) => g.password.push(c),
            Key::Back => {
                g.password.pop();
            }
            Key::Clear => g.password.clear(),
            Key::User(n) if !g.users.is_empty() => {
                g.user = (g.user as i32 + n).rem_euclid(g.users.len() as i32) as usize;
                g.password.clear();
            }
            Key::Session(n) if !g.sessions.is_empty() => g.session = (g.session as i32 + n).rem_euclid(g.sessions.len() as i32) as usize,
            Key::Go => {
                let (Some(user), Some(session)) = (g.users.get(g.user).cloned(), g.sessions.get(g.session).cloned()) else {
                    return self.say("Nobody to log in, or no session to start");
                };
                if g.password.is_empty() {
                    return self.say(&format!("Password for {}", user.1));
                }
                g.busy = true;
                let (tx, pw) = (g.tx.clone(), std::mem::take(&mut g.password));
                std::thread::spawn(move || {
                    let r = login(&user.0, &pw, &session);
                    if r.is_ok() {
                        let _ = std::fs::create_dir_all(state_dir());
                        let _ = std::fs::write(state_dir().join("last"), format!("{}\n{}\n", user.0, session.id));
                    }
                    let _ = tx.send(r);
                });
            }
            _ => {}
        }
        self.needs_redraw = true;
    }

    fn greeter_answer(&mut self, r: Result<(), String>) {
        if let Some(g) = self.greeter.as_mut() {
            g.busy = false;
        }
        match r {
            // the engine goes off, greetd starts the session once we're gone
            Ok(()) => {
                tracing::info!("greeter: logged in");
                self.launcher = None;
                self.log_out();
            }
            Err(e) => {
                tracing::info!("greeter: {e}");
                self.say(&e);
            }
        }
    }

    /// A click on the dash's left: the tabs change who or which session.
    pub fn greeter_click(&mut self, pos: smithay::utils::Point<i32, smithay::utils::Logical>) -> bool {
        let Some(g) = self.greeter.as_ref() else { return false };
        let (a, b) = tabs(&self.text, &self.layout, g.user_name(), g.session_name());
        if a.contains(pos) {
            self.greeter_key(Key::User(1));
            true
        } else if b.contains(pos) {
            self.greeter_key(Key::Session(1));
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people() {
        let p = "root:x:0:0::/root:/bin/bash\nanna:x:1000:1000:Anna K,,,:/home/anna:/bin/bash\nmari:x:1001:1001::/home/mari:/usr/bin/zsh\ngreeter:x:964:964::/var/lib/greeter:/usr/bin/nologin\nnobody:x:65534:65534::/:/usr/bin/nologin\nsvc:x:1002:1002::/:/usr/bin/false\n";
        assert_eq!(users_from(p), vec![("anna".into(), "Anna K".into()), ("mari".into(), "Mari".into())]);
    }
}

// ---- the look of whoever drove last
//
// Each driver's Glyde leaves its theme in /var/lib/glyde/look/<uid> (the folder is open to all,
// like /tmp: each can write only their own), and the login screen wears the newest one. Only a
// theme's name, on/off, and one of the photos that come with Glyde: nothing else is read from it.

fn looks_dir() -> PathBuf {
    std::env::var_os("GLYDE_LOOKS").map(PathBuf::from).unwrap_or_else(|| "/var/lib/glyde/look".into())
}

/// A photo the login screen may show: one that comes with Glyde, found by name.
fn shipped(p: &std::path::Path, year: &str) -> Option<PathBuf> {
    let q = crate::era::shipped_photos().join(year).join(p.file_name()?);
    q.is_file().then_some(q)
}

/// The session's part: the theme worn, for the login screen.
pub fn share_look(c: &crate::config::Config) {
    let dir = looks_dir();
    if !dir.is_dir() {
        return;
    }
    let photo = c.photo.get(&c.theme).and_then(|p| shipped(p, &c.theme));
    let mut text = format!("theme = {}\ntheme_road = {}\ntheme_photo = {}\n", c.theme, if c.theme_road { "on" } else { "off" }, if c.theme_photo { "on" } else { "off" });
    if let Some(p) = photo {
        text += &format!("photo = {}\n", p.display());
    }
    let uid = unsafe { libc::getuid() };
    let file = dir.join(uid.to_string());
    if std::fs::read_to_string(&file).is_ok_and(|t| t == text) {
        return;
    }
    // written beside it under a name of its own, then put in place in one step
    let tmp = dir.join(format!(".{uid}.{}", std::process::id()));
    let ok = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp).and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()));
    if ok.is_err() || std::fs::rename(&tmp, &file).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// The login screen's part: the newest look left there, if it is sound, over its own settings.
pub fn wear_last_look(c: &mut crate::config::Config) {
    use std::os::unix::fs::MetadataExt;
    let Ok(entries) = std::fs::read_dir(looks_dir()) else { return };
    let newest = entries
        .flatten()
        .filter_map(|e| {
            let m = std::fs::symlink_metadata(e.path()).ok()?;
            // a plain small file, owned by the one its name says
            let uid: u32 = e.file_name().to_str()?.parse().ok()?;
            (m.is_file() && m.len() < 4096 && m.uid() == uid && uid >= 1000).then(|| (m.mtime(), e.path()))
        })
        .max();
    let Some((_, path)) = newest else { return };
    let Ok(text) = std::fs::read_to_string(path) else { return };
    let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(" = ")).map(str::trim);
    let Some(theme) = get("theme").filter(|t| crate::era::known(t)) else { return };
    c.theme = theme.to_string();
    c.theme_road = get("theme_road") != Some("off");
    c.theme_photo = get("theme_photo") == Some("on");
    if let Some(p) = get("photo").map(PathBuf::from).and_then(|p| shipped(&p, theme)) {
        c.photo.insert(theme.to_string(), p);
    }
}
