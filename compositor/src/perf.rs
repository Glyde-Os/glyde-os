//! Is it smooth? `glyde msg perf`: how long frames take and how late input is handled,
//! since it was asked the last time.

use std::time::Duration;

/// Milliseconds since boot, the clock input events are stamped with.
pub fn monotonic_ms() -> u64 {
    // Safety: a plain call with a valid pointer to a local
    unsafe {
        let mut t: libc::timespec = std::mem::zeroed();
        libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t);
        t.tv_sec as u64 * 1000 + t.tv_nsec as u64 / 1_000_000
    }
}

#[derive(Default)]
struct Stat {
    n: u32,
    sum: f32,
    max: f32,
}

impl Stat {
    fn add(&mut self, ms: f32) {
        self.n += 1;
        self.sum += ms;
        self.max = self.max.max(ms);
    }
    fn text(&self) -> String {
        format!("{:.1} (worst {:.1}, {}x)", self.sum / self.n.max(1) as f32, self.max, self.n)
    }
}

#[derive(Default)]
pub struct Perf {
    build: Stat,
    draw: Stat,
    late: Stat,
    /// drawing the moving wallpaper, and until the screen took it (smoothed, ms)
    wall_draw: f32,
    wall_flip: f32,
    queued: Option<std::time::Instant>,
    /// its pictures since asked the last time
    wall_n: u32,
    wall_since: Option<std::time::Instant>,
}

impl Perf {
    pub fn frame(&mut self, build: Duration, draw: Duration) {
        self.build.add(build.as_secs_f32() * 1000.0);
        self.draw.add(draw.as_secs_f32() * 1000.0);
    }
    /// A frame with the moving wallpaper was handed to the screen.
    pub fn wall_frame(&mut self, draw: Duration) {
        let ms = draw.as_secs_f32() * 1000.0;
        self.wall_draw += (ms.min(300.0) - self.wall_draw) * 0.1;
        self.queued = Some(std::time::Instant::now());
        self.wall_n += 1;
    }
    /// The screen took a frame.
    pub fn flipped(&mut self) {
        if let Some(q) = self.queued.take() {
            self.wall_flip += ((q.elapsed().as_secs_f32() * 1000.0).min(300.0) - self.wall_flip) * 0.1;
        }
    }
    /// The pause between its pictures that this machine needs.
    pub fn wall_pause(&self) -> Duration {
        let mut ms = 0.0f32;
        // (drawing waits for the chip: it must leave room in a sixtieth of a second)
        if self.wall_draw > 13.5 {
            ms = ms.max(self.wall_draw * 2.4);
        }
        // more than a frame's time on the graphics chip
        if self.wall_flip > 26.0 {
            ms = ms.max(self.wall_flip * 2.0);
        }
        Duration::from_secs_f32(ms / 1000.0)
    }

    /// An input event stamped `at` is being handled now.
    pub fn input(&mut self, at: u32) {
        let late = (monotonic_ms() as u32).wrapping_sub(at);
        // (a clock that isn't ours: the nested window's)
        if late < 10_000 {
            self.late.add(late as f32);
        }
    }
    pub fn take(&mut self) -> String {
        let (b, d, l) = (std::mem::take(&mut self.build), std::mem::take(&mut self.draw), std::mem::take(&mut self.late));
        let fps = self.wall_since.map_or(0.0, |t| std::mem::take(&mut self.wall_n) as f32 / t.elapsed().as_secs_f32().max(0.1));
        self.wall_n = 0;
        self.wall_since = Some(std::time::Instant::now());
        format!(
            "ms: build {}  draw {}  input late {}  wall {fps:.0}/s draw {:.1} flip {:.1} pause {:?}",
            b.text(), d.text(), l.text(), self.wall_draw, self.wall_flip, self.wall_pause()
        )
    }
}
