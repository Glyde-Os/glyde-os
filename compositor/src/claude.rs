//! Claude Code conversations: the button on the dash (or Super+Shift+C) lists them, newest
//! first, to go on with one or start a new one. Super+C goes straight to the latest.
//! Titles are read from Claude Code's own files, in a thread, only when the list opens.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::SystemTime,
};

use smithay::reexports::{
    calloop::{
        channel::{self, Event},
        LoopHandle,
    },
    wayland_server::Resource,
};

use crate::Desk;

/// Conversations read for the list.
const MAX_READ: usize = 30;
/// The title is written again and again as the conversation grows: near the end is enough.
const TAIL: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Chat {
    pub id: String,
    pub dir: PathBuf,
    pub title: String,
    pub at: SystemTime,
    path: PathBuf,
    /// the Claude that has it open
    pub pid: Option<i32>,
    /// Delete was pressed once
    pub sure: bool,
}

fn projects() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join(".claude/projects"))
}

/// Conversation files, newest first.
fn files() -> Vec<(SystemTime, PathBuf)> {
    let Some(Ok(dirs)) = projects().map(std::fs::read_dir) else { return Vec::new() };
    let mut files: Vec<(SystemTime, PathBuf)> = dirs
        .flatten()
        .filter_map(|d| std::fs::read_dir(d.path()).ok())
        .flat_map(|d| d.flatten())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p)))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files
}

/// The folder of a conversation held in a terminal (others are programs talking to Claude).
fn folder(path: &Path) -> Option<PathBuf> {
    let lines = BufReader::new(std::fs::File::open(path).ok()?).lines();
    lines.take(60).map_while(Result::ok).find_map(|l| {
        let v: serde_json::Value = serde_json::from_str(&l).ok()?;
        let dir = PathBuf::from(v["cwd"].as_str()?);
        (v["entrypoint"] == "cli" && dir.is_dir()).then_some(dir)
    })
}

/// The title in these lines: the user's own, else Claude's, else the last thing asked.
fn title_in(text: &str) -> Option<String> {
    let (mut own, mut given, mut asked) = (None, None, None);
    for l in text.lines() {
        // only the short bookkeeping lines: the conversation itself is long
        if l.len() > 4000 || !(l.contains("-title\"") || l.contains("last-prompt")) {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(l) else { continue };
        let get = |k: &str| v[k].as_str().map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|s| !s.is_empty());
        match v["type"].as_str() {
            Some("custom-title") => own = get("customTitle").or(own),
            Some("ai-title") => given = get("aiTitle").or(given),
            Some("last-prompt") => asked = get("lastPrompt").or(asked),
            _ => {}
        }
    }
    own.or(given).or(asked)
}

fn title(path: &Path) -> String {
    let read = || -> std::io::Result<String> {
        let mut f = std::fs::File::open(path)?;
        let len = f.metadata()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(TAIL)))?;
        let mut bytes = Vec::new();
        f.take(TAIL).read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    };
    read().ok().and_then(|t| title_in(&t)).unwrap_or_else(|| "Untitled conversation".into())
}

/// Which Claude has which conversation open: its id → process. Claude Code notes this in
/// ~/.claude/sessions; notes left by one that is gone are told apart by its start time.
fn open_now() -> HashMap<String, i32> {
    let mut out = HashMap::new();
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return out };
    for e in std::fs::read_dir(home.join(".claude/sessions")).into_iter().flatten().flatten() {
        let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        let (Some(pid), Some(id)) = (v["pid"].as_i64(), v["sessionId"].as_str()) else { continue };
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
        // field 22, counted after the name (which may hold spaces)
        let started = stat.rsplit_once(')').and_then(|(_, r)| r.split_whitespace().nth(19).map(str::to_string));
        if v["procStart"].as_str().is_none_or(|s| started.as_deref() == Some(s)) {
            out.insert(id.to_string(), pid as i32);
        }
    }
    // and one started with the id on its command line
    for p in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        if !std::fs::read(p.path().join("comm")).is_ok_and(|c| c.starts_with(b"claude")) {
            continue;
        }
        let Some(pid) = p.file_name().to_str().and_then(|s| s.parse().ok()) else { continue };
        let Ok(cmd) = std::fs::read(p.path().join("cmdline")) else { continue };
        let mut args = cmd.split(|b| *b == 0).skip_while(|a| *a != b"--resume").skip(1);
        if let Some(id) = args.next().filter(|a| !a.is_empty()) {
            out.entry(String::from_utf8_lossy(id).into_owned()).or_insert(pid);
        }
    }
    out
}

fn chats() -> Vec<Chat> {
    let open = open_now();
    files()
        .into_iter()
        .take(MAX_READ)
        .filter_map(|(at, path)| {
            let dir = folder(&path)?;
            let id = path.file_stem()?.to_string_lossy().into_owned();
            Some(Chat { title: title(&path), pid: open.get(&id).copied(), id, dir, at, path, sure: false })
        })
        .collect()
}

/// Does `pid` run below `root`?
fn below(mut pid: i32, root: i32) -> bool {
    for _ in 0..12 {
        if pid == root {
            return true;
        }
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { return false };
        match stat.rsplit_once(')').and_then(|(_, r)| r.split_whitespace().nth(1)?.parse().ok()) {
            Some(p) if p > 1 => pid = p,
            _ => return false,
        }
    }
    false
}

/// Read the list in a thread; it goes into the open panel.
fn load(handle: &LoopHandle<'static, Desk>) {
    let (tx, rx) = channel::channel();
    let _ = handle.insert_source(rx, |event, _, state: &mut Desk| {
        if let Event::Msg(chats) = event {
            if let Some(l) = state.launcher.as_mut().filter(|l| l.claude.is_some()) {
                l.set_chats(chats);
                state.needs_redraw = true;
            }
        }
    });
    std::thread::spawn(move || {
        let _ = tx.send(chats());
    });
}

impl Desk {
    /// The dash button and Super+Shift+C: the conversations.
    pub fn toggle_claude(&mut self) {
        let was_open = self.launcher.take().is_some_and(|l| l.claude.is_some());
        self.needs_redraw = true;
        if was_open {
            return;
        }
        if crate::axel::claude_cli().is_none() {
            return self.say("Claude Code isn't installed (claude.ai/code)");
        }
        self.switcher = None;
        self.launcher = Some(crate::launcher::Launcher::open_claude());
        self.chrome.launcher_at = std::time::Instant::now();
        load(&self.loop_handle);
    }

    /// The gear that process runs in.
    fn gear_with(&self, pid: i32) -> Option<usize> {
        self.gears.iter().position(|w| {
            let Some(client) = w.toplevel().and_then(|t| t.wl_surface().client()) else { return false };
            client.get_credentials(&self.display_handle).is_ok_and(|c| below(pid, c.pid))
        })
    }

    /// Super+C: Claude Code. The one already open comes to the front; else the latest
    /// conversation goes on, in its own folder.
    pub fn open_claude(&mut self) {
        if let Some(i) = self.gear_running("claude") {
            return self.select(i);
        }
        let open = open_now();
        match files().into_iter().take(MAX_READ).find_map(|(_, p)| Some((folder(&p)?, p))) {
            // two programs must not write one conversation: a new one beside it, same folder
            Some((dir, p)) => {
                let id = p.file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|id| !open.contains_key(id));
                self.start_claude(&dir, id.as_deref());
            }
            None => self.start_claude(&crate::state::home(), None),
        }
    }

    /// A conversation from the list: to its window when it is open, else it goes on.
    pub fn open_chat(&mut self, c: &Chat) {
        // the list may be a while old
        match open_now().get(&c.id) {
            Some(pid) => match self.gear_with(*pid) {
                Some(i) => self.select(i),
                None => self.say("That conversation is open outside this desktop"),
            },
            None => self.start_claude(&c.dir, Some(&c.id)),
        }
    }

    /// A new conversation, in the folder of the latest one (Claude trusts it already).
    pub fn new_chat(&mut self) {
        let dir = files().into_iter().take(MAX_READ).find_map(|(_, p)| folder(&p));
        self.start_claude(&dir.unwrap_or_else(crate::state::home), None);
    }

    fn start_claude(&mut self, dir: &Path, id: Option<&str>) {
        let Some(cli) = crate::axel::claude_cli() else {
            return self.say("Claude Code isn't installed (claude.ai/code)");
        };
        // an error stays readable instead of closing the window
        let script = r#"if [ -n "$1" ]; then "$0" --resume "$1"; else "$0"; fi || { echo; echo "Claude Code ended with an error. Enter closes this."; read -r _; }"#;
        tracing::info!("claude: {} in {}", id.unwrap_or("new conversation"), dir.display());
        let term = self.terminal_cmd();
        let cli = cli.to_string_lossy().into_owned();
        let mut args: Vec<&str> = term.split_whitespace().collect();
        let prog = args.remove(0);
        args.extend(["-e", "sh", "-c", script, &cli, id.unwrap_or("")]);
        self.spawn_in(dir, prog, &args);
        self.say(if id.is_some() { "Claude Code: back to the conversation" } else { "Claude Code: a new conversation" });
    }

    /// Delete twice on a conversation: it goes to the trash. Never one that is open.
    pub fn trash_chat(&mut self, c: &Chat) {
        if open_now().contains_key(&c.id) {
            return self.say("That conversation is open: close it first");
        }
        tracing::info!("claude: {} to the trash", c.id);
        let mut args = vec!["trash".to_string(), "--".into(), c.path.to_string_lossy().into_owned()];
        // what belongs to it sits in a folder of the same name
        let side = c.path.with_extension("");
        if side.is_dir() {
            args.push(side.to_string_lossy().into_owned());
        }
        match std::process::Command::new("gio").args(&args).status() {
            Ok(s) if s.success() => self.say("Conversation moved to the trash"),
            _ => self.say("That conversation could not be moved to the trash"),
        }
        load(&self.loop_handle);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn titles() {
        let t = "{\"type\":\"last-prompt\",\"lastPrompt\":\"do  it\\nnow\"}\nbroken -title\" line\n{\"type\":\"ai-title\",\"aiTitle\":\"Old\"}\n{\"type\":\"ai-title\",\"aiTitle\":\"Fixing the car\"}\n";
        assert_eq!(super::title_in(t).as_deref(), Some("Fixing the car"));
        assert_eq!(super::title_in(t.lines().next().unwrap()).as_deref(), Some("do it now"));
        assert_eq!(super::title_in("{\"type\":\"user\",\"x\":\"ai-title\\\"\"}"), None);
    }

    #[test]
    fn below_finds_parents() {
        let me = std::process::id() as i32;
        assert!(super::below(me, me));
        assert!(super::below(me, std::os::unix::process::parent_id() as i32));
        assert!(!super::below(1, me));
    }

    /// cargo test real_list -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_list() {
        let t = std::time::Instant::now();
        let list = super::chats();
        println!("{:?}", t.elapsed());
        for c in list {
            println!("{} {:?} {} {:?}", &c.id[..8], c.pid, c.title, c.dir);
        }
    }
}
