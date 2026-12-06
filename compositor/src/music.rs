//! How loud the music is, for the Living Road. Only what the speakers play is heard (the
//! output's monitor, never a microphone), only while something plays and the road is seen,
//! and nothing of it is kept: just two numbers, the bass and the level.

use std::{
    io::Read,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
        Arc,
    },
    time::{Duration, Instant},
};

#[derive(Clone, Default)]
pub struct Music {
    inner: Arc<Inner>,
}

#[derive(Default)]
struct Inner {
    bass: AtomicU32,
    level: AtomicU32,
    running: AtomicBool,
    /// when the road was last drawn (ms since boot)
    wanted: AtomicU64,
}

fn now_ms() -> u64 {
    crate::perf::monotonic_ms()
}

impl Music {
    /// Bass and level, 0..1. Asking keeps the ear open.
    pub fn now(&self) -> (f32, f32) {
        let i = &self.inner;
        i.wanted.store(now_ms(), Relaxed);
        if !i.running.swap(true, Relaxed) {
            let inner = i.clone();
            std::thread::spawn(move || listen(&inner));
        }
        (f32::from_bits(i.bass.load(Relaxed)), f32::from_bits(i.level.load(Relaxed)))
    }
}

fn set(i: &Inner, bass: f32, level: f32) {
    i.bass.store(bass.to_bits(), Relaxed);
    i.level.store(level.to_bits(), Relaxed);
}

fn wanted(i: &Inner) -> bool {
    now_ms().saturating_sub(i.wanted.load(Relaxed)) < 3000
}

/// Does any program play something right now (not paused)?
fn playing() -> bool {
    let out = Command::new("pactl").args(["-f", "json", "list", "sink-inputs"]).stderr(Stdio::null()).output();
    let Ok(out) = out else { return false };
    serde_json::from_slice::<serde_json::Value>(&out.stdout)
        .ok()
        .and_then(|v| Some(v.as_array()?.iter().any(|s| s["corked"] == false && s["mute"] != true)))
        .unwrap_or(false)
}

fn listen(i: &Inner) {
    while wanted(i) {
        if playing() {
            hear(i);
            set(i, 0.0, 0.0);
        }
        // (hearing nothing, or nothing playing: look again in a while)
        for _ in 0..8 {
            if !wanted(i) {
                break;
            }
            std::thread::sleep(Duration::from_millis(400));
        }
    }
    set(i, 0.0, 0.0);
    i.running.store(false, Relaxed);
}

const RATE: f32 = 11025.0;

/// Listen until it has been quiet for a while or the road isn't seen.
fn hear(i: &Inner) {
    let child = Command::new("parec")
        .args(["--device=@DEFAULT_MONITOR@", "--format=s16le", "--rate=11025", "--channels=1", "--latency-msec=40", "--client-name=Glyde"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else { return };
    let Some(mut out) = child.stdout.take() else { return };
    let mut buf = [0u8; 2 * 368]; // a thirtieth of a second
    let mut meter = Meter::default();
    let mut heard = Instant::now();
    while wanted(i) && heard.elapsed() < Duration::from_secs(8) && out.read_exact(&mut buf).is_ok() {
        let (bass, level) = meter.block(buf.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0));
        if level > 0.0 {
            heard = Instant::now();
        }
        set(i, bass, level);
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Loudness against the loudest of the last seconds, so that quiet music dances too.
struct Meter {
    low: f32,
    low2: f32,
    top_bass: f32,
    top_level: f32,
}

impl Default for Meter {
    fn default() -> Self {
        Self { low: 0.0, low2: 0.0, top_bass: 0.02, top_level: 0.03 }
    }
}

impl Meter {
    fn block(&mut self, samples: impl Iterator<Item = f32>) -> (f32, f32) {
        // two one-pole filters at about 120 Hz
        let k = 1.0 - (-std::f32::consts::TAU * 120.0 / RATE).exp();
        let (mut b, mut l, mut n) = (0.0f32, 0.0f32, 0u32);
        for s in samples {
            self.low += (s - self.low) * k;
            self.low2 += (self.low - self.low2) * k;
            b += self.low2 * self.low2;
            l += s * s;
            n += 1;
        }
        let n = n.max(1) as f32;
        let (b, l) = ((b / n).sqrt(), (l / n).sqrt());
        if l < 0.0004 {
            return (0.0, 0.0);
        }
        self.top_bass = (self.top_bass * 0.996).max(b).max(0.004);
        self.top_level = (self.top_level * 0.996).max(l).max(0.006);
        // beats stand out: the quiet part between them goes to nothing
        let beat = ((b / self.top_bass) - 0.35).max(0.0) / 0.65;
        (beat.min(1.0), (l / self.top_level).min(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hears_bass_and_silence() {
        let tone = |hz: f32| (0..4096).map(move |i| (i as f32 * hz * std::f32::consts::TAU / RATE).sin() * 0.3);
        let (b, l) = Meter::default().block(tone(60.0));
        assert!(b > 0.9 && l > 0.9);
        let mut m = Meter::default();
        m.block(tone(60.0));
        let (b, _) = m.block(tone(3000.0));
        assert!(b < 0.1);
        assert_eq!(m.block((0..400).map(|_| 0.0)), (0.0, 0.0));
    }
}
