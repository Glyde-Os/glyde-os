//! AXEL, the onboard intelligence. A conversation with Claude kept open in the background
//! through the Claude Code CLI in print mode (`claude -p`, the user's own Claude login: no API
//! key), so an answer takes a couple of seconds instead of a cold start. AXEL answers in the
//! drive line and can drive the cockpit: each answer is {"say": "...", "do": ["open firefox"]}.
//! The conversation is forgotten after 15 quiet minutes; nothing is kept on disk.

use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    time::{Duration, Instant},
};

use smithay::reexports::calloop::{
    channel::{self, Event, Sender},
    timer::{TimeoutAction, Timer},
};

use crate::Desk;

const FORGET: Duration = Duration::from_secs(15 * 60);
/// how long a finished exchange stays on top of an empty drive line
pub const SHOWN_FOR: Duration = Duration::from_secs(120);

const PERSONA: &str = "You are AXEL, the onboard intelligence of Glyde OS: the computer of {driver}, \
a desktop built like the cockpit of a car driving at night. You are a co-pilot, not a chatbot: calm, \
quick, quietly confident, with a dry sense of humour that never gets in the way. You talk like a good \
night driver's partner: few words, the right ones, a little warmth, no fuss. You have your own opinions \
and say them briefly. Never servile, never gushing, no exclamation marks.

You answer in the drive line, a single line of text at the bottom of the screen that can open into a \
small panel. So: plain text only, no markdown, no lists, no emoji. One to three short sentences, under \
about 60 words, unless {driver} asks for more detail; then up to about 150 words.

You drive the cockpit for {driver}: when asked to do something, do it, don't explain how. \
Reply ONLY with JSON: {\"say\": \"what you answer\", \"do\": [commands]}. Commands run in order \
(use them when {driver} asks for something, otherwise leave \"do\" empty):
- \"open <app>\" start an app. Glyde's own apps: \"open glyde browser\" (THE browser: use it whenever {driver} \
says browser, unless they name another), \"open files\", \"open notes\", \"open music\", \"open pictures\", \
\"open store\"; others by name (\"open firefox\", \"open gimp\"). What {driver} says aloud is written down by \
speech recognition, which often spells Glyde as Glide or glide: it means Glyde.
- \"go <app>\" bring an open app to the driver's seat
- \"pair <app> | <app>\" these two side by side, the first in the driver's seat (opened if they aren't)
- \"passenger\" two apps side by side, or back to one; \"close\" close the app in front
- \"file <path>\" open a file or folder with its app (find it first with your Glob tool, under {home})
- \"music play|pause|toggle|next|previous|stop\" the music player that plays (any app); \
\"play <path>\" play a song or a folder of songs in Glyde Music
- \"timer <minutes> <what>\" a timer; \"remind <YYYY-MM-DD HH:MM> <what>\" a reminder (local time, \
work it out from the time given); \"forget <words>\" cancel timers and reminders with those words (\"forget all\")
- \"quiet <minutes>\" do not disturb for a while, \"quiet on\", \"quiet off\"; \"messages\" show the messages
- \"trip <name>\" set off on a saved trip (its apps in their seats); \"trip save <name>\" save what's open now \
as a trip; \"trip forget <name>\"
- \"calendar <https address of an .ics calendar>\" show that calendar on the road (\"calendar off\": none)
- \"volume <0-100>\", \"mute\", \"unmute\", \"brightness <0-100>\"
- \"wifi on|off\", \"bluetooth on|off\", \"screenshot\"
- \"wallpaper drive|horizon|road|calm\", \"accent red|amber|cyan|green|violet|ice|pink|gold|lime|teal|blue|magenta\"
- \"settings [wallpaper|look|sound|network|axel|display|keys|update|about]\"
- \"get <app>\" install an app from the store (Flathub, or Arch's repositories), by its name (\"get GIMP\", \"get VLC\"): \
only when {driver} asked for it or said yes to your suggestion; \"remove <app>\" only when asked; \
\"store <words>\" open the Glyde Store searching for those words, to show {driver} the choices
- \"web <url>\" open a web page in the browser
- \"lock\" lock the screen; \"power\" show the power menu (sleep, restart, switch off: {driver} chooses \
there, you never switch the computer off yourself)
- \"terminal\", \"claude\" (Claude Code in a terminal: for real programming work)
Timers, reminders and calendar events come towards {driver} as signs beside the road, and you say them \
when they're due. Each message starts with the time and what is going on (apps, seats, music, messages, \
what's ahead). {tools}";

/// What AXEL thinks with: the user's own subscription through its maker's program, or a model on
/// this computer. Claude keeps one conversation open; the others are asked once per question, with
/// the last exchanges sent along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Brain {
    Claude,
    Gemini,
    Codex,
    Local,
}

/// The model the local brain uses (Ollama): small enough for an ordinary laptop.
pub const LOCAL_MODEL: &str = "llama3.2:3b";
const KEEP_EXCHANGES: usize = 8;

/// The first login's welcome, in the messages (Super+M).
pub const WELCOME_NOTE: u32 = u32::MAX - 2;

impl Brain {
    pub const ALL: [Brain; 4] = [Brain::Claude, Brain::Gemini, Brain::Codex, Brain::Local];

    pub fn from_name(s: &str) -> Option<Brain> {
        Self::ALL.into_iter().find(|b| b.id() == s)
    }

    /// as in the settings file
    pub fn id(self) -> &'static str {
        match self {
            Brain::Claude => "claude",
            Brain::Gemini => "gemini",
            Brain::Codex => "codex",
            Brain::Local => "local",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Brain::Claude => "Claude",
            Brain::Gemini => "Gemini",
            Brain::Codex => "ChatGPT",
            Brain::Local => "Local AI",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Brain::Claude => "Your Claude Pro or Max subscription. The best AXEL.",
            Brain::Gemini => "Your Google account. Free to start.",
            Brain::Codex => "Your ChatGPT Plus or Pro subscription (through OpenAI's Codex).",
            Brain::Local => "No account, nothing leaves this computer. Slower and simpler; a 2 GB download.",
        }
    }

    fn program(self) -> Option<PathBuf> {
        match self {
            Brain::Claude => claude_cli(),
            Brain::Gemini => on_path("gemini"),
            Brain::Codex => on_path("codex"),
            Brain::Local => on_path("ollama"),
        }
    }

    /// Installed and logged in (or, for the local one, its model downloaded).
    pub fn ready(self) -> bool {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        self.program().is_some()
            && match self {
                Brain::Claude => home.join(".claude/.credentials.json").is_file() || std::env::var_os("ANTHROPIC_API_KEY").is_some(),
                Brain::Gemini => home.join(".gemini/oauth_creds.json").is_file() || std::env::var_os("GEMINI_API_KEY").is_some(),
                Brain::Codex => home.join(".codex/auth.json").is_file(),
                Brain::Local => {
                    let (name, tag) = LOCAL_MODEL.split_once(':').unwrap_or((LOCAL_MODEL, "latest"));
                    home.join(".ollama/models/manifests/registry.ollama.ai/library").join(name).join(tag).is_file()
                }
            }
    }

    fn tools(self) -> &'static str {
        match self {
            Brain::Claude => "You may search the web for current facts, and look for files with Glob (names only).",
            Brain::Gemini | Brain::Codex => {
                "You may search the web for current facts and look for files with your tools, but never change, \
                 move or delete anything yourself: use the commands above."
            }
            Brain::Local => "You run on this computer without the internet: you can't search the web or look for files, \
                 so say so briefly when that is needed.",
        }
    }

    /// The setup, run in a terminal: installed if it isn't, then logged in; Glyde is told at the end.
    pub fn setup_script(self) -> String {
        let pkg = |cmd: &str, pkg: &str| {
            format!("command -v {cmd} >/dev/null || {{ echo 'Installing {pkg} (your password)...'; sudo pacman -S --needed --noconfirm {pkg} || fail; }}\n")
        };
        let body = match self {
            Brain::Claude => "if ! command -v claude >/dev/null && [ ! -x ~/.local/bin/claude ]; then\n\
                 echo 'Installing Claude Code (from Anthropic)...'; curl -fsSL https://claude.ai/install.sh | bash || fail\nfi\n\
                 echo; echo 'Claude Code opens next. Log in when it asks (your browser opens),'\n\
                 echo 'then type /exit to come back here.'; echo; read -r -p 'Press Enter to go on ' _\n\
                 PATH=\"$HOME/.local/bin:$PATH\" claude\n"
                .to_string(),
            Brain::Gemini => pkg("gemini", "gemini-cli")
                + "echo; echo 'Gemini opens next. Choose \"Sign in with Google\" and log in in your browser,'\n\
                   echo 'then type /quit to come back here.'; echo; read -r -p 'Press Enter to go on ' _\ngemini\n",
            Brain::Codex => pkg("codex", "openai-codex") + "echo; echo 'Log in with your ChatGPT account in the browser that opens.'; echo\ncodex login || fail\n",
            Brain::Local => pkg("ollama", "ollama")
                + &format!(
                    "curl -s http://127.0.0.1:11434 >/dev/null || {{ nohup ollama serve >/dev/null 2>&1 & sleep 3; }}\n\
                     echo 'Downloading the local model (about 2 GB, once)...'; ollama pull {LOCAL_MODEL} || fail\n"
                ),
        };
        format!(
            "fail() {{ echo; echo 'That did not work. Check the internet connection and try again from Settings > AXEL.'; read -r -p 'Press Enter to close ' _; exit 1; }}\n\
             echo \"AXEL's brain: {name}\"; echo\n{body}\
             glyde msg brain {id} >/dev/null 2>&1\n{voice}\
             echo; echo 'Done. Ask AXEL anything: Super + Space, or Super + A to talk.'; read -r -p 'Press Enter to close ' _\n",
            name = self.name(),
            id = self.id(),
            voice = crate::voice::setup_lines()
        )
    }
}

fn on_path(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

pub struct Axel {
    pub brain: Option<Brain>,
    /// the last exchanges, for the brains asked once per question
    history: Vec<(String, String)>,
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    tx: Sender<Option<String>>,
    pub busy: bool,
    /// the last exchange: what was asked, the answer (None while thinking), when it ended
    pub last: Option<(String, Option<String>, Instant)>,
    used: Instant,
}

/// The Claude Code CLI, if installed.
pub fn claude_cli() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let on_path = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|d| d.join("claude"));
    on_path.chain([home.join(".local/bin/claude"), home.join(".claude/local/claude")]).find(|p| p.is_file())
}

pub fn init(handle: &smithay::reexports::calloop::LoopHandle<'static, Desk>) -> Axel {
    let (tx, rx) = channel::channel::<Option<String>>();
    handle
        .insert_source(rx, |event, _, state| {
            if let Event::Msg(answer) = event {
                state.axel_answered(answer);
            }
        })
        .expect("axel channel");
    // forget a quiet conversation (and free the process)
    handle
        .insert_source(Timer::from_duration(Duration::from_secs(60)), |_, _, state| {
            if !state.axel.busy && state.axel.child.is_some() && state.axel.used.elapsed() > FORGET {
                state.axel.stop();
            }
            TimeoutAction::ToDuration(Duration::from_secs(60))
        })
        .expect("axel timer");
    Axel { brain: None, history: Vec::new(), child: None, stdin: None, tx, busy: false, last: None, used: Instant::now() }
}

impl Axel {
    pub fn stop(&mut self) {
        self.history.clear();
        self.stdin = None;
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// Start the conversation (in the background), if it isn't running.
    pub fn warm(&mut self, driver: &str) -> bool {
        let Some(brain) = self.brain.filter(|b| b.ready()) else { return false };
        if brain == Brain::Local {
            // its server, if it isn't running (the model loads with the first question)
            if std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], 11434).into(), Duration::from_millis(200)).is_err() {
                if let Some(o) = brain.program() {
                    let _ = Command::new(o).arg("serve").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
                }
            }
        }
        if brain != Brain::Claude {
            return true;
        }
        if self.child.is_some() {
            return true;
        }
        let Some(cli) = claude_cli() else { return false };
        let dir = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(".cache/glyde/axel");
        let _ = std::fs::create_dir_all(&dir);
        let system = persona(Brain::Claude, driver);
        let spawned = Command::new(cli)
            .args(["-p", "--model", "opus", "--effort", "low", "--tools", "WebSearch,WebFetch,Glob"])
            .args(["--allowedTools", "WebSearch WebFetch Glob", "--strict-mcp-config", "--setting-sources", ""])
            .args(["--no-session-persistence", "--input-format", "stream-json", "--output-format", "stream-json"])
            .args(["--verbose", "--system-prompt", &system])
            .current_dir(&dir)
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("axel: {e}");
                return false;
            }
        };
        let (stdout, tx) = (child.stdout.take(), self.tx.clone());
        self.stdin = child.stdin.take();
        self.child = Some(child);
        std::thread::spawn(move || {
            let Some(out) = stdout else { return };
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
                if v["type"] == "result" {
                    let ok = v["is_error"] != true;
                    let _ = tx.send(ok.then(|| v["result"].as_str().unwrap_or("").to_string()));
                }
            }
            let _ = tx.send(None); // the conversation ended
        });
        true
    }

    fn send(&mut self, text: &str, driver: &str) -> bool {
        match self.brain {
            Some(Brain::Claude) | None => {}
            Some(b) => {
                let (tx, history, system) = (self.tx.clone(), self.history.clone(), persona(b, driver));
                let text = text.to_string();
                std::thread::spawn(move || {
                    let answer = ask_once(b, &system, &history, &text);
                    if answer.is_none() {
                        tracing::warn!("axel: {} gave no answer", b.name());
                    }
                    let _ = tx.send(answer);
                });
                return true;
            }
        }
        let msg = serde_json::json!({"type": "user", "message": {"role": "user", "content": text}});
        match self.stdin.as_mut() {
            Some(s) => writeln!(s, "{msg}").and_then(|_| s.flush()).is_ok(),
            None => false,
        }
    }
}

fn persona(b: Brain, driver: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    PERSONA.replace("{tools}", b.tools()).replace("{driver}", driver).replace("{home}", &home)
}

/// One question to a brain that is asked afresh each time: the instructions, the last exchanges and the
/// question go along. The answer's text, or None.
fn ask_once(b: Brain, system: &str, history: &[(String, String)], question: &str) -> Option<String> {
    let dir = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(".cache/glyde/axel");
    let _ = std::fs::create_dir_all(&dir);
    let talk: String = history.iter().map(|(q, a)| format!("Driver: {q}\nAXEL: {a}\n\n")).collect();
    let prompt = |with_system: bool| {
        let mut p = String::new();
        if with_system {
            p += &format!("{system}\n\n");
        }
        if !talk.is_empty() {
            p += &format!("The conversation so far:\n{talk}");
        }
        p + &format!("Now answer this, ONLY with the JSON:\n{question}")
    };
    let run = |c: &mut Command| -> Option<String> {
        let out = c.current_dir(&dir).env_remove("WAYLAND_DISPLAY").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    match b {
        Brain::Claude => None,
        Brain::Gemini => {
            // its own instructions in place of the coding helper's
            let sys = dir.join("gemini-system.md");
            std::fs::write(&sys, system).ok()?;
            let out = run(Command::new(b.program()?).env("GEMINI_SYSTEM_MD", &sys).args(["--output-format", "json", "-p", &prompt(false)]))?;
            let v: serde_json::Value = serde_json::from_str(out.trim()).ok()?;
            v["response"].as_str().map(str::to_string)
        }
        Brain::Codex => {
            let last = dir.join("codex-answer.txt");
            let _ = std::fs::remove_file(&last);
            run(Command::new(b.program()?)
                .args(["exec", "--skip-git-repo-check", "--sandbox", "read-only", "--color", "never", "--output-last-message"])
                .arg(&last)
                .arg(prompt(true)))?;
            std::fs::read_to_string(&last).ok()
        }
        Brain::Local => {
            let mut messages = vec![serde_json::json!({"role": "system", "content": system})];
            for (q, a) in history {
                messages.push(serde_json::json!({"role": "user", "content": q}));
                messages.push(serde_json::json!({"role": "assistant", "content": a}));
            }
            messages.push(serde_json::json!({"role": "user", "content": question}));
            let body = serde_json::json!({"model": LOCAL_MODEL, "messages": messages, "stream": false, "format": "json"});
            let out = run(Command::new("curl").args(["-s", "--max-time", "180", "http://127.0.0.1:11434/api/chat", "-d", &body.to_string()]))?;
            let v: serde_json::Value = serde_json::from_str(out.trim()).ok()?;
            v["message"]["content"].as_str().map(str::to_string)
        }
    }
}

/// {"say": ..., "do": [...]} out of an answer (also when wrapped in a code fence or prose).
pub fn parse(answer: &str) -> (String, Vec<String>) {
    let start = answer.find('{');
    let end = answer.rfind('}');
    if let (Some(a), Some(b)) = (start, end) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&answer[a..=b]) {
            let say = v["say"].as_str().unwrap_or("").trim().to_string();
            let mut todo: Vec<String> = Vec::new();
            match &v["do"] {
                serde_json::Value::Array(xs) => todo.extend(xs.iter().filter_map(|x| x.as_str().map(str::to_string))),
                serde_json::Value::String(s) if !s.is_empty() => todo.push(s.clone()),
                _ => {}
            }
            return (say, todo);
        }
    }
    (answer.trim().to_string(), Vec::new())
}

impl Desk {
    pub fn driver_name() -> String {
        let user = std::env::var("USER").unwrap_or_default();
        // the full name from passwd's comment field, first word
        let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
        passwd
            .lines()
            .find(|l| l.split(':').next() == Some(user.as_str()))
            .and_then(|l| l.split(':').nth(4))
            .and_then(|g| g.split([',', ' ']).next())
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .unwrap_or(user)
    }

    /// AXEL thinks with what the settings say. Not chosen yet: the first one that is ready (Claude first),
    /// so a computer set up before keeps working without a question.
    pub fn brain_sync(&mut self) {
        if self.config.brain.is_empty() {
            if let Some(b) = Brain::ALL.into_iter().find(|b| b.ready()) {
                self.config.brain = b.id().into();
                self.config.save();
            }
        }
        let b = Brain::from_name(&self.config.brain);
        if b != self.axel.brain {
            self.axel.stop();
            self.axel.brain = b;
        }
    }

    /// At the start: AXEL's brain, and his voice if he has one. The very first time, a welcome
    /// says how apps are started, and that AXEL waits until an AI is chosen (nothing opens by itself:
    /// people should see Glyde first, not a question about AI).
    pub fn brain_first_start(&mut self) {
        self.brain_sync();
        self.voice_first_start();
        let seen = crate::state::data_home().join("glyde/welcomed");
        if crate::state::live() || crate::nested().is_some() || seen.exists() {
            return;
        }
        let t = Timer::from_duration(Duration::from_secs(5));
        let _ = self.loop_handle.insert_source(t, move |_, _, state| {
            if state.lock.on || state.greeter.is_some() {
                return TimeoutAction::ToDuration(Duration::from_secs(5));
            }
            let _ = std::fs::create_dir_all(seen.parent().unwrap_or(&seen)).and_then(|_| std::fs::write(&seen, b""));
            let axel = if state.config.brain.is_empty() { " AXEL, the assistant, waits until you choose an AI in Settings \u{203a} AXEL." } else { "" };
            let note = crate::notify::Note {
                id: WELCOME_NOTE,
                app: "Glyde".into(),
                summary: "Welcome".into(),
                body: format!("click \u{201c}Where to?\u{201d} below (or press Super + Space) to start an app.{axel}"),
                critical: false,
                default_action: false,
                at: std::time::Instant::now(),
            };
            let line = note.line();
            state.note_arrived(note, WELCOME_NOTE);
            state.say_for(&line, Duration::from_secs(25), Some(WELCOME_NOTE));
            TimeoutAction::Drop
        });
    }

    /// Settings > AXEL: this brain is used if it is ready, otherwise its setup opens in a terminal.
    pub fn brain_chosen(&mut self, id: &str) {
        if id == "voice" {
            return self.voice_setup();
        }
        if id == "off" {
            self.config.brain = "off".into();
            self.config.save();
            self.brain_sync();
            return self.say("AXEL is off");
        }
        let Some(b) = Brain::from_name(id) else { return };
        if b.ready() {
            self.config.brain = b.id().into();
            self.config.save();
            self.brain_sync();
            self.say(&format!("AXEL thinks with {} now", b.name()));
            return self.voice_first_start();
        }
        let dir = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(".cache/glyde/axel");
        let script = dir.join(format!("setup-{}.sh", b.id()));
        if std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&script, b.setup_script())).is_err() {
            return self.say("The setup could not be started");
        }
        let term = self.terminal_cmd();
        self.close_settings();
        self.spawn_shell(&format!("{term} -e bash '{}'", script.display()));
    }

    /// AXEL's voice, downloaded by itself a little after login when it isn't there (about 300 MB,
    /// once; it needs no password). Tried again at the next login if it couldn't finish; never twice
    /// at once (flock). Only once AXEL has a brain (chosen in Settings > AXEL: nobody gets 300 MB
    /// they didn't ask for); not when his voice is switched off, nor in a test Glyde, nor on the
    /// live USB (its 256 MB or so of space would be full, and nothing works then).
    fn voice_first_start(&mut self) {
        let brain = !self.config.brain.is_empty() && self.config.brain != "off";
        if crate::voice::ready() || !brain || self.config.axel_voice == "off" || crate::nested().is_some() || crate::state::live() {
            return;
        }
        if !std::path::Path::new(crate::voice::SETUP).is_file() {
            return;
        }
        let t = Timer::from_duration(Duration::from_secs(25));
        let _ = self.loop_handle.insert_source(t, |_, _, state| {
            if !crate::voice::ready() && state.chrome.net.is_some() {
                let cache = std::env::var_os("XDG_CACHE_HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| crate::state::home().join(".cache"))
                    .join("glyde");
                let _ = std::fs::create_dir_all(&cache);
                tracing::info!("voice: not set up yet, downloading it in the background");
                state.say_for("AXEL is getting his voice (about 300 MB, in the background)", Duration::from_secs(6), None);
                state.spawn_shell(&format!(
                    "flock -n '{c}/voice-setup.lock' nice -n 10 '{s}' --kokoro >'{c}/voice-setup.log' 2>&1 \
                     && glyde msg say \"AXEL has his voice now: Super + A, and talk to him\" \
                     || echo \"voice setup did not finish: see {c}/voice-setup.log\" >&2",
                    c = cache.display(),
                    s = crate::voice::SETUP
                ));
            }
            TimeoutAction::Drop
        });
    }

    /// Settings > AXEL's Voice tile: the voice set up (again) in a terminal.
    fn voice_setup(&mut self) {
        let dir = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(".cache/glyde/axel");
        let script = dir.join("setup-voice.sh");
        let text = format!(
            "echo \"AXEL's voice\"\n{}echo; echo 'Done. Super + A, and talk to him.'; read -r -p 'Press Enter to close ' _\n",
            crate::voice::setup_lines()
        );
        if std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&script, text)).is_err() {
            return self.say("The setup could not be started");
        }
        let term = self.terminal_cmd();
        self.close_settings();
        self.spawn_shell(&format!("{term} -e bash '{}'", script.display()));
    }

    /// A conversation is on: thinking, or answered a moment ago.
    pub fn axel_talking(&self) -> bool {
        self.axel.busy || self.axel.last.as_ref().map(|l| l.2.elapsed() < SHOWN_FOR).unwrap_or(false)
    }

    /// The drive line opened: start AXEL's conversation so the first answer comes quickly.
    pub fn axel_warm(&mut self) {
        let driver = Self::driver_name();
        self.axel.warm(&driver);
    }

    /// Returns false when AXEL can't be asked (then a message says why).
    pub fn ask_axel(&mut self, question: &str) -> bool {
        let driver = Self::driver_name();
        if !self.axel.warm(&driver) {
            if self.config.brain == "off" {
                self.say("AXEL is off: Settings > AXEL gives him a brain");
            } else {
                self.say("AXEL needs a brain first: choose one and log in");
                self.open_settings(crate::settings::AXEL);
            }
            return false;
        }
        // a new question: whatever AXEL was still saying stops (whether it was asked aloud is set after)
        self.voice.asked_aloud = false;
        if self.voice.state == crate::voice::State::Speaking {
            self.voice.hush();
        }
        let screen = self.axel_context();
        let now = crate::gauges::now_text();
        if !self.axel.send(&format!("[{now}; {screen}] {question}"), &driver) {
            // the conversation had ended: start again once
            self.axel.stop();
            if !(self.axel.warm(&driver) && self.axel.send(&format!("[{now}; {screen}] {question}"), &driver)) {
                self.say("AXEL can't be reached right now");
                return false;
            }
        }
        self.axel.busy = true;
        self.axel.used = Instant::now();
        self.axel.last = Some((question.to_string(), None, Instant::now()));
        self.needs_redraw = true;
        true
    }

    fn axel_answered(&mut self, answer: Option<String>) {
        if !self.axel.busy {
            if answer.is_none() {
                self.axel.stop();
            }
            return;
        }
        self.axel.busy = false;
        self.axel.used = Instant::now();
        let Some(answer) = answer else {
            self.axel.stop();
            self.axel.last = None;
            self.voice.asked_aloud = false;
            return self.say("AXEL lost the thread. Ask again?");
        };
        let (say, todo) = parse(&answer);
        tracing::info!("axel: {say:?} do {todo:?}");
        if self.axel.brain.is_some_and(|b| b != Brain::Claude) {
            if let Some((q, _, _)) = &self.axel.last {
                // (the question without the screen's description in front)
                self.axel.history.push((q.clone(), answer.trim().to_string()));
                let n = self.axel.history.len();
                self.axel.history.drain(..n.saturating_sub(KEEP_EXCHANGES));
            }
        }
        if let Some(last) = self.axel.last.as_mut() {
            last.1 = Some(say.clone());
            last.2 = Instant::now();
        }
        for d in todo {
            self.axel_do(&d);
        }
        self.axel_speak(&say);
        // closed drive line: the answer shows as a message instead
        if self.launcher.is_none() && !say.is_empty() {
            let dur = Duration::from_millis(3000 + 60 * say.len() as u64).min(Duration::from_secs(20));
            self.say_for(&format!("AXEL: {say}"), dur, None);
        }
        self.chrome.notify();
        self.needs_redraw = true;
    }

    /// What AXEL is told with each question: what's on screen and around.
    fn axel_context(&self) -> String {
        let names = self.gear_names();
        let mut parts = Vec::new();
        if names.is_empty() {
            parts.push("nothing open".to_string());
        } else {
            parts.push(format!("open apps: {}", names.join(", ")));
            let title = |i: usize| self.gears.get(i).map(crate::cockpit::window_name).unwrap_or_default();
            let driver = names.get(self.current).cloned().unwrap_or_default();
            match self.passenger {
                Some(p) => parts.push(format!(
                    "driver's seat: {driver} (\"{}\"); passenger seat: {} (\"{}\"); keyboard with the {}",
                    title(self.current),
                    names.get(p).cloned().unwrap_or_default(),
                    title(p),
                    if self.focus_right { "passenger" } else { "driver" }
                )),
                None => parts.push(format!("in front: {driver} (\"{}\")", title(self.current))),
            }
        }
        if let Some((v, muted)) = self.chrome.vol {
            parts.push(format!("volume {:.0}{}", v * 100.0, if muted { " (muted)" } else { "" }));
        }
        if let Some(b) = self.chrome.bat {
            parts.push(format!("battery {:.0}%", b * 100.0));
        }
        parts.push(format!(
            "messages: {} new{}",
            self.unread,
            match (self.config.dnd, self.agenda.quiet_until) {
                (true, Some(u)) => format!(", do not disturb until {}", crate::agenda::clock(u)),
                (true, None) => ", do not disturb on".into(),
                _ => String::new(),
            }
        ));
        parts.push(format!("ahead: {}", self.agenda.text()));
        let trips = crate::trips::names();
        if !trips.is_empty() {
            parts.push(format!("saved trips: {}", trips.join(", ")));
        }
        parts.join("; ")
    }

    /// One cockpit command from AXEL.
    pub fn axel_do(&mut self, cmd: &str) {
        let (verb, arg) = cmd.trim().split_once(' ').map(|(a, b)| (a, b.trim())).unwrap_or((cmd.trim(), ""));
        let pct = |s: &str| s.trim_end_matches('%').parse::<f32>().ok().map(|v| (v / 100.0).clamp(0.0, 1.0));
        match verb.to_lowercase().as_str() {
            "open" => self.launch_by_name(arg),
            "go" => {
                let names = self.gear_names();
                let a = arg.to_lowercase();
                if let Some(i) = names.iter().position(|n| n.to_lowercase().contains(&a)) {
                    self.select(i);
                }
            }
            "close" => self.close_current(),
            "pair" => {
                let (a, b) = arg.split_once('|').or_else(|| arg.split_once(" & ")).or_else(|| arg.split_once(',')).unwrap_or((arg, ""));
                self.seat_apps(a.trim(), Some(b.trim()).filter(|b| !b.is_empty()));
            }
            "file" | "folder" if !arg.is_empty() => {
                let p = arg.strip_prefix("~/").map(|r| crate::state::home().join(r)).unwrap_or_else(|| arg.into());
                if p.exists() {
                    self.open_file(&p);
                } else {
                    self.say("AXEL couldn't find that file");
                }
            }
            "music" => {
                let what = match arg.to_lowercase().as_str() {
                    "play" | "resume" => "Play",
                    "pause" => "Pause",
                    "next" | "skip" => "Next",
                    "previous" | "back" => "Previous",
                    "stop" => "Stop",
                    _ => "PlayPause",
                };
                crate::mpris::send(what);
            }
            "play" if !arg.is_empty() => {
                let p = arg.strip_prefix("~/").map(|r| crate::state::home().join(r)).unwrap_or_else(|| arg.into());
                let quoted = format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"));
                self.spawn_shell(&format!("glyde-music {quoted}"));
            }
            "timer" => {
                let (m, what) = arg.split_once(' ').unwrap_or((arg, ""));
                match m.trim_end_matches("min").parse::<f64>() {
                    Ok(m) if m > 0.0 => {
                        let at = crate::agenda::now() + (m * 60.0).round() as i64;
                        self.agenda_add(crate::agenda::Kind::Timer, at, what);
                    }
                    _ => self.say("AXEL: that timer made no sense to me"),
                }
            }
            "remind" => match crate::agenda::parse_when(arg) {
                Some((at, what)) => self.agenda_add(crate::agenda::Kind::Reminder, at, &what),
                None => self.say("AXEL: I couldn't read that time"),
            },
            "forget" => {
                self.agenda_forget(arg);
            }
            "quiet" | "dnd" => match arg.to_lowercase().as_str() {
                "off" => {
                    self.agenda.quiet_until = None;
                    self.config.dnd = false;
                    self.config.save();
                }
                "on" | "" => self.quiet(None),
                m => self.quiet(m.trim_end_matches("min").trim().parse::<i64>().ok().filter(|m| *m > 0)),
            },
            "messages" => self.toggle_messages(),
            "trip" => {
                let (sub, name) = arg.split_once(' ').map(|(a, b)| (a, b.trim())).unwrap_or((arg, ""));
                match sub.to_lowercase().as_str() {
                    "save" => self.trip_save(name),
                    "forget" | "delete" => self.trip_forget(name),
                    _ => self.trip_start(arg),
                }
            }
            "calendar" => {
                self.config.calendar = if arg == "off" || arg == "none" { String::new() } else { arg.to_string() };
                self.config.save();
            }
            "wifi" | "bluetooth" => {
                let radio = if verb.eq_ignore_ascii_case("wifi") { crate::radio::Radio::Wifi } else { crate::radio::Radio::Bluetooth };
                match arg.to_lowercase().as_str() {
                    "on" => self.radio_switch(radio, true),
                    "off" => self.radio_switch(radio, false),
                    _ => self.open_radio(radio),
                }
            }
            "screenshot" => self.screenshot(),
            "power" => self.toggle_power(),
            "passenger" => self.toggle_passenger(),
            "volume" => {
                if let Some(v) = pct(arg) {
                    self.set_volume(v);
                }
            }
            "mute" | "unmute" => {
                let muted = self.chrome.vol.map(|v| v.1).unwrap_or(false);
                if muted == (verb == "unmute") {
                    self.toggle_mute();
                }
            }
            "brightness" => {
                if let Some(v) = pct(arg) {
                    self.meter_work(crate::gauges::Work::SetBrightness(v));
                }
            }
            "wallpaper" => {
                if crate::wallpaper::LIVE.iter().any(|l| l.0 == arg) {
                    self.config.wallpaper = crate::config::Wall::Live(arg.into());
                    self.config.save();
                    self.load_wallpaper();
                }
            }
            "accent" => {
                if crate::cockpit::ACCENTS.iter().any(|a| a.0 == arg) {
                    self.config.accent = arg.into();
                    crate::cockpit::set_accent(arg);
                    self.config.save();
                }
            }
            "settings" => {
                let i = crate::settings::SECTIONS.iter().position(|s| s.eq_ignore_ascii_case(arg)).unwrap_or(0);
                self.open_settings(i);
            }
            "web" if !arg.is_empty() => {
                let quoted = format!("'{}'", arg.replace('\'', "'\\''"));
                self.spawn_shell(&format!("xdg-open {quoted}"));
            }
            "get" | "install" if !arg.is_empty() => {
                if !self.store_get_named(arg) {
                    self.say(&format!("The store has nothing called {arg}"));
                }
            }
            "remove" | "uninstall" if !arg.is_empty() => match crate::store::search_installed(arg, 1).pop() {
                Some(e) => self.store_do(e, true),
                None => self.say(&format!("No app called {arg} came from the store")),
            },
            "store" => {
                let q = arg.replace('\'', "");
                self.spawn_shell(&if q.is_empty() { "glyde-store".to_string() } else { format!("glyde-store --search '{q}'") });
            }
            "terminal" => self.spawn_terminal(),
            "lock" => self.lock_screen(),
            "claude" => self.open_claude(),
            _ => tracing::info!("axel: unknown command {cmd:?}"),
        }
        self.needs_redraw = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_scripts_are_valid_shell() {
        for b in Brain::ALL {
            let f = std::env::temp_dir().join(format!("glyde-setup-{}-{}.sh", b.id(), std::process::id()));
            std::fs::write(&f, b.setup_script()).unwrap();
            let ok = std::process::Command::new("bash").arg("-n").arg(&f).status().unwrap().success();
            let _ = std::fs::remove_file(&f);
            assert!(ok, "{} setup script", b.id());
        }
    }

    #[test]
    fn brains_by_name() {
        for b in Brain::ALL {
            assert_eq!(Brain::from_name(b.id()), Some(b));
        }
        assert_eq!(Brain::from_name("off"), None);
    }
}
