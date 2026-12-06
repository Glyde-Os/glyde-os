//! AXEL's voice, all on this machine: he speaks with piper and hears with whisper-cli
//! (tools/voice-setup.sh puts them in ~/.local/share/glyde/voice). Nothing is recorded until
//! Mod+A is pressed, and the microphone closes by itself when the driver goes quiet. What was
//! heard is only text after that: the recording is deleted once whisper has read it.
//! Speaking and listening both feed `level`: AXEL's lights on the dash move with the sound.

use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use smithay::reexports::calloop::channel::{self, Event, Sender};

use crate::Desk;

/// how long a quiet stretch ends what the driver says
const QUIET_END: Duration = Duration::from_millis(1100);
/// nothing said this long after opening the microphone: give up
const NOTHING: Duration = Duration::from_secs(6);
const LONGEST: Duration = Duration::from_secs(20);
const MIC_RATE: u32 = 16_000;
/// the lights follow the sound in steps this long
const STEP: Duration = Duration::from_millis(20);

pub enum Heard {
    /// the words (empty: nothing understood)
    Text(String),
    /// whisper is reading the recording
    Reading,
    Failed(String),
    Spoke,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Quiet,
    Listening,
    Reading,
    Speaking,
}

pub struct Voice {
    tx: Sender<Heard>,
    pub state: State,
    /// loudness 0..1 now (the microphone)
    mic_level: Arc<AtomicU32>,
    /// the speech's loudness in STEPs, from when it began to play
    speech: Arc<Mutex<(Option<Instant>, Vec<f32>)>>,
    stop: Arc<AtomicBool>,
    /// Mod+A again while listening: what was said so far goes to whisper now
    finish: Arc<AtomicBool>,
    children: Arc<Mutex<Vec<Child>>>,
    /// the question was spoken: the answer is spoken too
    pub asked_aloud: bool,
}

pub fn dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| {
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(".local/share")
    });
    base.join("glyde/voice")
}

/// The program that turns a line of text into raw 16-bit mono speech: Kokoro when it is set
/// up (more natural, kept loaded by tools/axel-say.py), else piper.
struct Speaker {
    bin: PathBuf,
    args: Vec<std::ffi::OsString>,
    lib: Option<PathBuf>,
    rate: u32,
}

fn kokoro() -> Option<(PathBuf, PathBuf)> {
    let d = dir().join("kokoro");
    let (py, say) = (d.join("venv/bin/python"), d.join("axel-say.py"));
    (py.is_file() && say.is_file() && d.join("kokoro.onnx").is_file()).then_some((py, say))
}

fn speaker() -> Option<Speaker> {
    if let Some((py, say)) = kokoro() {
        return Some(Speaker { bin: py, args: vec!["-I".into(), say.into()], lib: None, rate: 24_000 });
    }
    let (bin, model, rate) = piper()?;
    let lib = bin.parent().map(|p| p.to_path_buf());
    Some(Speaker { bin, args: vec!["--model".into(), model.into(), "--output-raw".into()], lib, rate })
}

/// Kokoro takes a few seconds to load: start now (the driver is still talking).
fn warm() {
    if let Some((py, say)) = kokoro() {
        let _ = Command::new(py).arg("-I").arg(say).arg("--warm").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|mut c| {
            std::thread::spawn(move || c.wait());
        });
    }
}

fn piper() -> Option<(PathBuf, PathBuf, u32)> {
    let d = dir();
    let (bin, model) = (d.join("piper/piper"), d.join("axel.onnx"));
    if !bin.is_file() || !model.is_file() {
        return None;
    }
    let rate = std::fs::read_to_string(d.join("axel.onnx.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v["audio"]["sample_rate"].as_u64())
        .unwrap_or(22_050) as u32;
    Some((bin, model, rate))
}

fn whisper() -> Option<(PathBuf, PathBuf)> {
    let model = dir().join("whisper.bin");
    let bin = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|d| d.join("whisper-cli"))
        .find(|p| p.is_file())?;
    model.is_file().then_some((bin, model))
}

pub fn can_speak() -> bool {
    speaker().is_some()
}

/// Speaks with the natural voice (Kokoro) and can listen: everything voice-setup.sh gives.
pub fn ready() -> bool {
    kokoro().is_some() && whisper().is_some()
}

/// Where the package puts the voice's setup (it downloads into ~/.local/share/glyde/voice)
pub const SETUP: &str = "/usr/local/share/glyde/setup/tools/voice-setup.sh";

/// The shell lines that give AXEL his voice when he hasn't one: hearing (whisper-cpp, from Arch)
/// and the voice itself, downloaded once and run on this PC only. Part of every AI's setup, and
/// what Settings > AXEL's Voice tile runs.
pub fn setup_lines() -> String {
    let setup = std::path::Path::new(SETUP)
        .is_file()
        .then(|| SETUP.to_string())
        .or_else(|| {
            // a Glyde run from its source folder (the developer's own PC)
            let here = std::env::current_exe().ok()?.ancestors().nth(4)?.join("tools/voice-setup.sh");
            here.is_file().then(|| here.display().to_string())
        })
        .unwrap_or_else(|| SETUP.to_string());
    format!(
        "if [ ! -s \"${{XDG_DATA_HOME:-$HOME/.local/share}}/glyde/voice/kokoro/kokoro.onnx\" ] || ! command -v whisper-cli >/dev/null; then\n\
         echo; echo \"AXEL's voice: so he can speak and listen (about 300 MB, once; it all stays on this PC)...\"\n\
         command -v whisper-cli >/dev/null || sudo pacman -S --needed --noconfirm whisper-cpp || echo 'whisper-cpp could not be installed: AXEL will speak but not listen.'\n\
         if [ -x '{setup}' ]; then '{setup}' --kokoro || echo \"The voice did not download: try again from Settings > AXEL.\"\n\
         else echo 'The voice setup is missing ({setup}).'; fi\n\
         fi\n"
    )
}

/// loudness of 16-bit samples, 0..1, rising quickly with speech
fn loudness(s: &[i16]) -> f32 {
    if s.is_empty() {
        return 0.0;
    }
    let rms = (s.iter().map(|&v| (v as f32 / 32768.0).powi(2)).sum::<f32>() / s.len() as f32).sqrt();
    (rms * 6.0).sqrt().min(1.0)
}

fn samples(bytes: &[u8]) -> Vec<i16> {
    bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect()
}

fn wav(path: &std::path::Path, pcm: &[i16], rate: u32) -> std::io::Result<()> {
    let data = pcm.len() as u32 * 2;
    let mut f = std::fs::File::create(path)?;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?; // PCM
    f.write_all(&1u16.to_le_bytes())?; // mono
    f.write_all(&rate.to_le_bytes())?;
    f.write_all(&(rate * 2).to_le_bytes())?;
    f.write_all(&2u16.to_le_bytes())?;
    f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&data.to_le_bytes())?;
    for s in pcm {
        f.write_all(&s.to_le_bytes())?;
    }
    Ok(())
}

pub fn init(handle: &smithay::reexports::calloop::LoopHandle<'static, Desk>) -> Voice {
    let (tx, rx) = channel::channel::<Heard>();
    handle
        .insert_source(rx, |event, _, state| {
            if let Event::Msg(h) = event {
                state.voice_event(h);
            }
        })
        .expect("voice channel");
    Voice {
        tx,
        state: State::Quiet,
        mic_level: Arc::new(AtomicU32::new(0)),
        speech: Arc::new(Mutex::new((None, Vec::new()))),
        stop: Arc::new(AtomicBool::new(false)),
        finish: Arc::new(AtomicBool::new(false)),
        children: Arc::new(Mutex::new(Vec::new())),
        asked_aloud: false,
    }
}

/// The sound's strength, 0..1 (root mean square): what tells speech from the room's noise
fn rms(s: &[i16]) -> f32 {
    if s.is_empty() {
        return 0.0;
    }
    (s.iter().map(|&v| (v as f32 / 32768.0).powi(2)).sum::<f32>() / s.len() as f32).sqrt()
}

/// How much stronger than the room's noise speech must be, and the least it can be: a quiet room
/// still needs real speech, and a noisy microphone (a laptop's at full gain hisses at ~0.05) can
/// still be talked over.
fn speech_bar(floor: f32) -> f32 {
    (floor * 2.5).clamp(0.012, 0.4)
}

/// Some laptops start with the microphone at 100% and its boost up, which is nothing but hiss:
/// the first time AXEL listens, such a microphone is turned down to 60% (once per account).
fn tame_microphone() {
    let marker = crate::state::home().join(".local/state/glyde/mic-level-set");
    if marker.exists() {
        return;
    }
    let _ = Command::new("sh")
        .arg("-c")
        .arg(format!(
            "v=$(wpctl get-volume @DEFAULT_AUDIO_SOURCE@ 2>/dev/null | awk '{{print $2}}'); \
             [ -n \"$v\" ] && awk -v v=\"$v\" 'BEGIN{{exit !(v >= 1.0)}}' && wpctl set-volume @DEFAULT_AUDIO_SOURCE@ 0.6; \
             mkdir -p '{d}' && touch '{m}'",
            d = marker.parent().map(|p| p.display().to_string()).unwrap_or_default(),
            m = marker.display()
        ))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|mut c| std::thread::spawn(move || c.wait()));
}

impl Voice {
    /// Silence: stop speaking or listening (a recording in progress is dropped).
    pub fn hush(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for mut c in self.children.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.state = State::Quiet;
        self.mic_level.store(0, Ordering::Relaxed);
        if let Ok(mut s) = self.speech.lock() {
            *s = (None, Vec::new());
        }
    }

    fn fresh(&mut self) -> Arc<AtomicBool> {
        self.hush();
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = stop.clone();
        stop
    }

    /// How loud AXEL or the driver is right now (None: neither is talking).
    pub fn level(&self) -> Option<f32> {
        match self.state {
            State::Quiet => None,
            State::Reading => Some(0.0),
            State::Listening => Some(f32::from_bits(self.mic_level.load(Ordering::Relaxed))),
            State::Speaking => {
                let s = self.speech.lock().ok()?;
                let (Some(t0), env) = (&s.0, &s.1) else { return Some(0.0) };
                let i = (t0.elapsed().as_millis() / STEP.as_millis()) as usize;
                Some(env.get(i).copied().unwrap_or(0.0))
            }
        }
    }

    pub fn speak(&mut self, text: &str) -> bool {
        let Some(sp) = speaker() else {
            tracing::info!("voice: AXEL can't speak, his voice isn't set up (Settings > AXEL > Voice)");
            return false;
        };
        let rate = sp.rate;
        let stop = self.fresh();
        let mut cmd = Command::new(&sp.bin);
        cmd.args(&sp.args);
        if let Some(lib) = &sp.lib {
            cmd.env("LD_LIBRARY_PATH", lib);
        }
        let piper = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let play = Command::new("pw-play")
            .args(["--raw", "--format", "s16", "--channels", "1", "--media-role", "Communication"])
            .args(["--rate", &rate.to_string(), "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let (mut piper, mut play) = match (piper, play) {
            (Ok(a), Ok(b)) => (a, b),
            (a, b) => {
                if let Err(e) = &a {
                    tracing::warn!("voice: the speaker {} didn't start: {e}", sp.bin.display());
                }
                if let Err(e) = &b {
                    tracing::warn!("voice: pw-play didn't start: {e}");
                }
                for mut c in [a.ok(), b.ok()].into_iter().flatten() {
                    let _ = c.kill();
                }
                tracing::warn!("axel's voice: piper or pw-play didn't start");
                return false;
            }
        };
        if let Some(mut i) = piper.stdin.take() {
            // one line: piper reads a line at a time
            let _ = writeln!(i, "{}", text.replace('\n', " "));
        }
        let (Some(mut out), Some(mut sink)) = (piper.stdout.take(), play.stdin.take()) else { return false };
        if let Ok(mut c) = self.children.lock() {
            c.extend([piper, play]);
        }
        self.state = State::Speaking;
        let (speech, tx, children) = (self.speech.clone(), self.tx.clone(), self.children.clone());
        let step_bytes = (rate as usize * STEP.as_millis() as usize / 1000) * 2;
        std::thread::spawn(move || {
            let mut buf = vec![0u8; step_bytes];
            let mut started = false;
            loop {
                if stop.load(Ordering::SeqCst) {
                    return;
                }
                let mut got = 0;
                while got < buf.len() {
                    match out.read(&mut buf[got..]) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => got += n,
                    }
                }
                if got == 0 {
                    break;
                }
                let chunk = &buf[..got - got % 2];
                if let Ok(mut s) = speech.lock() {
                    if !started {
                        // (pw-play starts a moment after its first bytes)
                        s.0 = Some(Instant::now() + Duration::from_millis(60));
                        started = true;
                    }
                    s.1.push(loudness(&samples(chunk)));
                }
                if sink.write_all(chunk).is_err() {
                    break;
                }
            }
            drop(sink);
            // wait for pw-play to finish the sound (not piper: it's done)
            let player = children.lock().ok().and_then(|mut c| c.pop());
            if let Some(mut p) = player {
                let _ = p.wait();
            }
            if !stop.load(Ordering::SeqCst) {
                let _ = tx.send(Heard::Spoke);
            }
        });
        true
    }

    /// Open the microphone; it closes after a quiet stretch, and whisper reads what was said.
    pub fn listen(&mut self) -> Result<(), String> {
        let Some((wbin, wmodel)) = whisper() else {
            return Err("AXEL can't listen yet: run tools/voice-setup.sh (and install whisper-cpp)".into());
        };
        let stop = self.fresh();
        let finish = Arc::new(AtomicBool::new(false));
        self.finish = finish.clone();
        warm();
        tame_microphone();
        let mut rec = Command::new("pw-record")
            .args(["--raw", "--format", "s16", "--channels", "1", "--rate", &MIC_RATE.to_string(), "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("the microphone didn't open: {e}"))?;
        let Some(mut out) = rec.stdout.take() else { return Err("the microphone didn't open".into()) };
        if let Ok(mut c) = self.children.lock() {
            c.push(rec);
        }
        self.state = State::Listening;
        let (level, tx, children) = (self.mic_level.clone(), self.tx.clone(), self.children.clone());
        std::thread::spawn(move || {
            let began = Instant::now();
            let mut pcm: Vec<i16> = Vec::new();
            let mut buf = vec![0u8; (MIC_RATE as usize / 50) * 2]; // 20 ms
            let (mut heard_at, mut last_loud): (Option<Instant>, Instant) = (None, Instant::now());
            // the room's noise: the average strength of the first moments, before anyone speaks
            let (mut noise, mut noise_n, mut floor, mut loudest) = (0.0f32, 0u32, 0.0f32, 0.0f32);
            let mut finished = false;
            loop {
                if stop.load(Ordering::SeqCst) {
                    return;
                }
                if finish.load(Ordering::SeqCst) {
                    finished = true;
                    break;
                }
                let n = match out.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                let s = samples(&buf[..n - n % 2]);
                let l = loudness(&s);
                level.store(l.to_bits(), Ordering::Relaxed);
                pcm.extend_from_slice(&s);
                let r = rms(&s);
                if heard_at.is_none() && began.elapsed() < Duration::from_millis(400) {
                    noise += r;
                    noise_n += 1;
                    floor = noise / noise_n as f32;
                    continue;
                }
                loudest = loudest.max(r);
                let loud = r > speech_bar(floor);
                if loud {
                    last_loud = Instant::now();
                    heard_at.get_or_insert(last_loud);
                }
                let done = match heard_at {
                    Some(_) => last_loud.elapsed() > QUIET_END,
                    None => began.elapsed() > NOTHING,
                };
                if done || began.elapsed() > LONGEST {
                    break;
                }
            }
            // the microphone off before anything else
            if let Ok(mut c) = children.lock() {
                for mut ch in c.drain(..) {
                    let _ = ch.kill();
                    let _ = ch.wait();
                }
            }
            level.store(0, Ordering::Relaxed);
            if stop.load(Ordering::SeqCst) {
                return;
            }
            // Mod+A again: sent as it is (unless it was hardly a moment)
            let said_enough = finished && pcm.len() > MIC_RATE as usize / 2;
            if heard_at.is_none() && !said_enough {
                tracing::info!(
                    "voice: heard nothing (room noise {:.3}, loudest {:.3}, speech needs {:.3}; 1.0 = full scale)",
                    floor,
                    loudest,
                    speech_bar(floor)
                );
                let _ = tx.send(Heard::Text(String::new()));
                return;
            }
            let _ = tx.send(Heard::Reading);
            let file = std::env::temp_dir().join(format!("glyde-heard-{}.wav", std::process::id()));
            if let Err(e) = wav(&file, &pcm, MIC_RATE) {
                let _ = tx.send(Heard::Failed(format!("couldn't keep what you said: {e}")));
                return;
            }
            let threads = std::thread::available_parallelism().map(|n| n.get().min(6)).unwrap_or(4).to_string();
            let read = Command::new(wbin)
                .args(["-m"])
                .arg(wmodel)
                .args(["-f"])
                .arg(&file)
                .args(["-l", "auto", "-nt", "-np", "-t", &threads])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output();
            let _ = std::fs::remove_file(&file);
            match read {
                Ok(o) if o.status.success() => {
                    let text = String::from_utf8_lossy(&o.stdout);
                    let mut words = text.split_whitespace().collect::<Vec<_>>().join(" ");
                    // whisper's notes about the sound, not words
                    for tag in ["[BLANK_AUDIO]", "[MUSIC]", "(silence)", "[silence]"] {
                        words = words.replace(tag, "");
                    }
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                    let _ = tx.send(Heard::Text(words.trim().to_string()));
                }
                Ok(o) => {
                    tracing::warn!("voice: whisper-cli failed ({})", o.status);
                    let _ = tx.send(Heard::Failed("whisper couldn't read what you said".into()));
                }
                Err(e) => {
                    tracing::warn!("voice: whisper-cli didn't start: {e}");
                    let _ = tx.send(Heard::Failed("whisper couldn't read what you said".into()));
                }
            }
        });
        Ok(())
    }
}

impl Desk {
    /// Mod+A: talk to AXEL (again: stop him, or stop listening early).
    pub fn axel_listen(&mut self) {
        use State::*;
        match self.voice.state {
            Speaking => {
                self.voice.hush();
            }
            // listening: done talking, what was said goes to him now
            Listening => self.voice.finish.store(true, Ordering::SeqCst),
            Reading => {
                self.voice.hush();
                self.say("AXEL stopped listening");
            }
            Quiet => {
                if let Err(e) = self.voice.listen() {
                    return self.say(&e);
                }
                self.open_axel_line();
            }
        }
        self.needs_redraw = true;
    }

    /// The drive line, as AXEL's own (as his light opens it).
    pub fn open_axel_line(&mut self) {
        if self.launcher.as_ref().is_some_and(|l| l.axel_only) {
            return;
        }
        if self.launcher.is_some() {
            self.launcher = None;
        }
        self.toggle_launcher();
        if let Some(l) = self.launcher.as_mut() {
            l.axel_only = true;
            l.axel_first = true;
            l.filter();
        }
    }

    fn voice_event(&mut self, h: Heard) {
        match h {
            Heard::Reading => self.voice.state = State::Reading,
            Heard::Spoke => self.voice.state = State::Quiet,
            Heard::Failed(why) => {
                self.voice.state = State::Quiet;
                self.say(&why);
            }
            Heard::Text(words) => {
                tracing::info!("voice: heard {words:?}");
                self.voice.state = State::Quiet;
                if words.is_empty() {
                    self.say("AXEL didn't catch that");
                } else {
                    self.open_axel_line();
                    if self.ask_axel(&words) {
                        self.voice.asked_aloud = true;
                    }
                }
            }
        }
        self.needs_redraw = true;
    }

    /// AXEL answered: say it aloud when asked aloud (or always, as the settings say).
    pub fn axel_speak(&mut self, say: &str) {
        let aloud = std::mem::take(&mut self.voice.asked_aloud);
        let wanted = match self.config.axel_voice.as_str() {
            "always" => true,
            "off" => false,
            _ => aloud,
        };
        if wanted && !say.is_empty() {
            if !self.voice.speak(say) && !can_speak() && !NO_VOICE_TOLD.swap(true, std::sync::atomic::Ordering::Relaxed) {
                // (once a session: where his voice comes from)
                self.say_for("AXEL has no voice yet: Settings > AXEL > Voice", std::time::Duration::from_secs(6), None);
            }
            self.needs_redraw = true;
        }
    }
}

/// Told once a session that AXEL has no voice
static NO_VOICE_TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_is_heard_over_a_noisy_laptop_microphone() {
        // the test laptop: hiss at rms 1000-2500, speech at 5000-22000 (of 32768)
        let (hiss_lo, hiss_hi, speech_lo) = (1000.0 / 32768.0, 2500.0 / 32768.0, 5000.0 / 32768.0);
        let bar = speech_bar((hiss_lo + hiss_hi) / 2.0);
        assert!(bar > hiss_hi && bar < speech_lo, "bar {bar}");
        // a quiet room still needs real speech, a hissing one stays possible to talk over
        assert!(speech_bar(0.0) >= 0.012 && speech_bar(0.3) <= 0.4);
        let tone: Vec<i16> = (0..320).map(|i| ((i as f32 * 0.3).sin() * 8000.0) as i16).collect();
        assert!(rms(&tone) > bar);
    }

    #[test]
    fn silence_is_quiet_and_speech_is_loud() {
        assert_eq!(loudness(&[0; 320]), 0.0);
        let tone: Vec<i16> = (0..320).map(|i| ((i as f32 * 0.3).sin() * 8000.0) as i16).collect();
        assert!(loudness(&tone) > 0.5);
    }

    #[test]
    fn a_wav_has_its_header() {
        let p = std::env::temp_dir().join(format!("glyde-wav-test-{}.wav", std::process::id()));
        wav(&p, &[1, -1, 2], 16_000).unwrap();
        let b = std::fs::read(&p).unwrap();
        let _ = std::fs::remove_file(&p);
        assert_eq!(&b[..4], b"RIFF");
        assert_eq!(b.len(), 44 + 6);
        assert_eq!(u32::from_le_bytes([b[24], b[25], b[26], b[27]]), 16_000);
    }
}
