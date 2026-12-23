//! The instruments: CPU, memory, battery, volume, network and the clock, every two seconds. A redraw only happens
//! when a gauge gains or loses a segment or the minute changes. Reading them (wpctl alone takes 40 ms) and
//! changing sound or brightness happens on a thread of its own: the desktop never waits for it.

use std::{
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

use smithay::reexports::calloop::{
    channel::{self, Event},
    EventLoop,
};

use crate::{cockpit::Gauge, Desk};

const EVERY: Duration = Duration::from_secs(2);
const SEGMENTS: f32 = 12.0;
const SINK: &str = "@DEFAULT_AUDIO_SINK@";

/// What the thread is asked to do.
pub enum Work {
    /// percent up or down
    Volume(i32),
    SetVolume(f32),
    Mute,
    Brightness(i32),
    SetBrightness(f32),
}

/// What it reports back.
enum News {
    Meters { cpu: Option<f32>, mem: Option<f32>, bat: Option<f32>, vol: Option<(f32, bool)>, net: Option<f32>, flow: f32, on_battery: bool },
    Sound { vol: Option<(f32, bool)>, say: Option<String> },
    Say(String),
}

pub fn init(event_loop: &mut EventLoop<Desk>, state: &mut Desk) {
    let (work_tx, work_rx) = std::sync::mpsc::channel();
    let (news_tx, news_rx) = channel::channel();
    state.meters = Some(work_tx);
    std::thread::spawn(move || worker(work_rx, news_tx));
    event_loop
        .handle()
        .insert_source(news_rx, |event, _, state| {
            if let Event::Msg(news) = event {
                state.meter_news(news);
            }
        })
        .expect("gauges channel");
}

fn worker(work: Receiver<Work>, news: channel::Sender<News>) {
    let mut last = cpu_times();
    let mut got_bytes = (Instant::now(), received());
    let mut next = Instant::now() + Duration::from_millis(300);
    let mut waiting: Option<Work> = None;
    loop {
        let got = match waiting.take() {
            Some(w) => Ok(w),
            None => work.recv_timeout(next.saturating_duration_since(Instant::now())),
        };
        let sent = match got {
            Ok(mut w) => {
                // a dragged slider sends many: only the newest of a kind counts
                while let Ok(newer) = work.try_recv() {
                    match (&w, &newer) {
                        (Work::SetVolume(_), Work::SetVolume(_)) | (Work::SetBrightness(_), Work::SetBrightness(_)) => w = newer,
                        _ => {
                            waiting = Some(newer);
                            break;
                        }
                    }
                }
                news.send(carry_out(w))
            }
            Err(RecvTimeoutError::Timeout) => {
                next = Instant::now() + EVERY;
                let now = cpu_times();
                let cpu = match (last, now) {
                    (Some((b0, t0)), Some((b1, t1))) if t1 > t0 => Some(b1.saturating_sub(b0) as f32 / (t1 - t0) as f32),
                    _ => None,
                };
                last = now;
                let bytes = (Instant::now(), received());
                let rate = bytes.1.saturating_sub(got_bytes.1) as f32 / (bytes.0 - got_bytes.0).as_secs_f32().max(0.1);
                got_bytes = bytes;
                news.send(News::Meters { cpu, mem: mem_used(), bat: battery(), vol: volume(), net: network(), flow: flow(rate), on_battery: on_battery() })
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if sent.is_err() {
            return;
        }
    }
}

fn carry_out(w: Work) -> News {
    let by = |step: i32| format!("{}%{}", step.abs(), if step > 0 { "+" } else { "-" });
    let to = |v: f32| format!("{}%", (v * 100.0).round() as i32);
    match w {
        Work::Volume(step) => {
            let _ = run("wpctl", &["set-mute", SINK, "0"]);
            let _ = run("wpctl", &["set-volume", "-l", "1.0", SINK, &by(step)]);
            let vol = volume();
            let say = match vol {
                Some((v, _)) => format!("Volume {}%", (v * 100.0).round()),
                None => "No sound device".into(),
            };
            News::Sound { vol, say: Some(say) }
        }
        Work::SetVolume(v) => {
            let _ = run("wpctl", &["set-mute", SINK, "0"]);
            let _ = run("wpctl", &["set-volume", SINK, &to(v)]);
            News::Sound { vol: volume(), say: None }
        }
        Work::Mute => {
            let _ = run("wpctl", &["set-mute", SINK, "toggle"]);
            let vol = volume();
            let say = match vol {
                Some((_, true)) => "Sound off".into(),
                Some((v, false)) => format!("Sound on, {}%", (v * 100.0).round()),
                None => "No sound device".into(),
            };
            News::Sound { vol, say: Some(say) }
        }
        // -m: "device,class,current,percent,max"
        Work::Brightness(step) => match run("brightnessctl", &["-m", "set", &by(step)]) {
            Some(out) => News::Say(format!("Brightness {}", out.split(',').nth(3).unwrap_or(""))),
            None => News::Say("Brightness can't be changed here".into()),
        },
        Work::SetBrightness(v) => {
            let _ = run("brightnessctl", &["-q", "set", &to(v)]);
            News::Sound { vol: volume(), say: None }
        }
    }
}

/// (busy, total) jiffies from the first line of /proc/stat
fn cpu_times() -> Option<(u64, u64)> {
    let stat = std::fs::read_to_string("/proc/stat").ok()?;
    let v: Vec<u64> = stat.lines().next()?.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
    if v.len() < 5 {
        return None;
    }
    let total: u64 = v.iter().take(8).sum();
    let idle = v[3] + v[4]; // idle + iowait
    Some((total - idle, total))
}

fn mem_used() -> Option<f32> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let field = |name: &str| {
        info.lines()
            .find(|l| l.starts_with(name))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse::<f32>().ok())
    };
    let (total, avail) = (field("MemTotal:")?, field("MemAvailable:")?);
    Some(1.0 - avail / total)
}

/// Local time as "HH:MM".
fn clock() -> String {
    // Safety: plain libc calls with valid pointers to locals
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return String::new();
        }
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    }
}

/// Charge 0..1 of the first battery, if the machine has one.
fn battery() -> Option<f32> {
    let dir = std::fs::read_dir("/sys/class/power_supply").ok()?;
    for e in dir.flatten() {
        if e.file_name().to_string_lossy().starts_with("BAT") {
            let cap = std::fs::read_to_string(e.path().join("capacity")).ok()?;
            return cap.trim().parse::<f32>().ok().map(|c| (c / 100.0).clamp(0.0, 1.0));
        }
    }
    None
}

/// Wi-Fi link quality (0..1), 1.0 for a wired link, None when nothing is up.
fn network() -> Option<f32> {
    let wireless = std::fs::read_to_string("/proc/net/wireless").unwrap_or_default();
    let mut best: Option<f32> = None;
    for line in wireless.lines().skip(2) {
        let mut it = line.split_whitespace();
        let (Some(iface), _, Some(q)) = (it.next(), it.next(), it.next()) else { continue };
        let iface = iface.trim_end_matches(':');
        if !is_up(iface) {
            continue;
        }
        let q = q.trim_end_matches('.').parse::<f32>().unwrap_or(0.0) / 70.0;
        best = Some(best.unwrap_or(0.0).max(q.clamp(0.0, 1.0)));
    }
    let wired = std::fs::read_dir("/sys/class/net").ok().into_iter().flatten().flatten().any(|e| {
        let name = e.file_name().to_string_lossy().to_string();
        name.starts_with("en") || name.starts_with("eth")
    } && is_up(&e.file_name().to_string_lossy()));
    if wired {
        return Some(1.0);
    }
    best
}

fn is_up(iface: &str) -> bool {
    std::fs::read_to_string(format!("/sys/class/net/{iface}/operstate")).map(|s| s.trim() == "up").unwrap_or(false)
}

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd).args(args).stderr(std::process::Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// "Volume: 0.40 [MUTED]" from wpctl.
fn volume() -> Option<(f32, bool)> {
    let s = run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])?;
    let v = s.split_whitespace().nth(1)?.parse::<f32>().ok()?;
    Some((v, s.contains("MUTED")))
}

/// Local time in hours, 0..24.
pub fn hour() -> f32 {
    // Safety: plain libc calls with valid pointers to locals
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return 23.0;
        }
        tm.tm_hour as f32 + tm.tm_min as f32 / 60.0 + tm.tm_sec as f32 / 3600.0
    }
}

/// Is the battery being emptied?
fn on_battery() -> bool {
    std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().any(|e| {
        e.file_name().to_string_lossy().starts_with("BAT")
            && std::fs::read_to_string(e.path().join("status")).is_ok_and(|s| s.trim() == "Discharging")
    })
}

/// Bytes that have come in from the network.
fn received() -> u64 {
    std::fs::read_to_string("/proc/net/dev")
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once(':'))
        .filter(|(i, _)| i.trim().starts_with(['e', 'w']))
        .filter_map(|(_, r)| r.split_whitespace().next()?.parse::<u64>().ok())
        .sum()
}

/// How much is coming in, felt: 30 kB/s is nothing, 20 MB/s is a flood.
fn flow(bytes_per_s: f32) -> f32 {
    ((bytes_per_s / 30_000.0).max(1.0).log10() / 2.8).min(1.0)
}

/// "THU 3 DEC", for the dash.
pub fn short_date() -> String {
    const DAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
    const MONTHS: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
    // Safety: plain libc calls with valid pointers to locals
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return String::new();
        }
        format!("{} {} {}", DAYS[tm.tm_wday as usize % 7], tm.tm_mday, MONTHS[tm.tm_mon as usize % 12])
    }
}

/// "Sunday 20 December"
pub fn long_date() -> String {
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    // Safety: plain libc calls with valid pointers to locals
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return String::new();
        }
        format!("{} {} {}", DAYS[tm.tm_wday.rem_euclid(7) as usize], tm.tm_mday, MONTHS[tm.tm_mon.rem_euclid(12) as usize])
    }
}

pub fn date() -> String {
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const MONTHS: [&str; 12] =
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    // Safety: plain libc calls with valid pointers to locals
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return String::new();
        }
        format!("{} {} {} {}", DAYS[tm.tm_wday as usize % 7], tm.tm_mday, MONTHS[tm.tm_mon as usize % 12], tm.tm_year + 1900)
    }
}

impl Desk {
    /// Hand sound or brightness work to the thread.
    pub fn meter_work(&self, w: Work) {
        if let Some(tx) = &self.meters {
            let _ = tx.send(w);
        }
    }

    fn meter_news(&mut self, news: News) {
        let seg = |v: f32| (v * SEGMENTS).round() as i32;
        let vol_seg = |v: Option<(f32, bool)>| v.map(|(v, m)| (seg(v), m));
        match news {
            News::Meters { cpu, mem, bat, vol, net, flow, on_battery } => {
                self.drive.want_net = flow;
                self.drive.want_speed = cpu.unwrap_or(self.chrome.cpu);
                self.chrome.on_battery = on_battery;
                self.battery_warning(bat);
                self.update_tick();
                if let Some(s) = self.weather.news() {
                    self.say(&s);
                }
                let cpu = cpu.unwrap_or(self.chrome.cpu);
                let mem = mem.unwrap_or(self.chrome.mem);
                let clock = clock();
                let changed = seg(cpu) != seg(self.chrome.cpu)
                    || seg(mem) != seg(self.chrome.mem)
                    || bat.map(seg) != self.chrome.bat.map(seg)
                    || vol_seg(vol) != vol_seg(self.chrome.vol)
                    || net.map(seg) != self.chrome.net.map(seg)
                    || clock != self.chrome.clock
                    // a terminal that started or left a program gets its new name
                    || self.gear_names() != self.drawn_names;
                self.chrome.cpu = cpu;
                self.chrome.mem = mem;
                self.chrome.bat = bat;
                self.chrome.vol = vol;
                self.chrome.net = net;
                self.chrome.clock = clock;
                self.drive.record([cpu, flow, mem]);
                self.needs_redraw |= changed;
            }
            News::Sound { vol, say } => {
                self.chrome.vol = vol;
                self.needs_redraw = true;
                if let Some(s) = say {
                    self.say(&s);
                }
            }
            News::Say(s) => self.say(&s),
        }
    }

    /// Once at 20, 10 and 5 percent.
    fn battery_warning(&mut self, bat: Option<f32>) {
        let Some(b) = bat else { return };
        let b = (b * 100.0).round() as u32;
        if !self.chrome.on_battery {
            self.chrome.bat_warned = 100;
            return;
        }
        let Some(step) = [5, 10, 20].into_iter().find(|s| b <= *s) else { return };
        if step < self.chrome.bat_warned {
            self.chrome.bat_warned = step;
            self.chrome.show_cabin(Duration::from_secs(12), false);
            let s = if step <= 5 { format!("Battery {b}%: plug in now, it will sleep soon") } else { format!("Battery {b}%: time to charge") };
            tracing::info!("battery {b}%");
            self.say_for(&s, Duration::from_secs(if step <= 5 { 30 } else { 12 }), None);
            self.drive.overtake();
        }
    }

    pub fn change_volume(&mut self, step: i32) {
        self.meter_work(Work::Volume(step));
    }

    pub fn toggle_mute(&mut self) {
        self.meter_work(Work::Mute);
    }

    pub fn change_brightness(&mut self, step: i32) {
        self.meter_work(Work::Brightness(step));
    }

    pub fn set_volume(&mut self, v: f32) {
        self.chrome.vol = self.chrome.vol.map(|_| (v, false));
        self.meter_work(Work::SetVolume(v));
        self.needs_redraw = true;
    }

    /// A click on an instrument says what it shows, in words.
    pub fn gauge_clicked(&mut self, g: Gauge) {
        let pct = |v: f32| (v * 100.0).round() as i32;
        let text = match g {
            Gauge::Clock => return self.toggle_calendar(),
            Gauge::Vol => return self.toggle_mute(),
            Gauge::Bat if self.toggle_modes() => return,
            Gauge::Bat => self.battery_line(),
            // the networks around; nested, it is the outer desktop's business
            Gauge::Net if crate::nested().is_none() => return self.toggle_radio(crate::radio::Radio::Wifi),
            Gauge::Net => match self.chrome.net {
                None => "Offline".into(),
                Some(q) if q >= 1.0 => "Online".into(),
                Some(q) => format!("Wi-Fi signal {}%", pct(q)),
            },
            Gauge::Ram => format!("Memory {}% used", pct(self.chrome.mem)),
            Gauge::Cpu => format!("Processor {}% busy", pct(self.chrome.cpu)),
        };
        self.say(&text);
    }

    /// "Battery 76%, discharging"
    pub fn battery_line(&self) -> String {
        let pct = |v: f32| (v * 100.0).round() as i32;
        {
            {
                let status = std::fs::read_dir("/sys/class/power_supply")
                    .ok()
                    .into_iter()
                    .flatten()
                    .flatten()
                    .find(|e| e.file_name().to_string_lossy().starts_with("BAT"))
                    .and_then(|e| std::fs::read_to_string(e.path().join("status")).ok())
                    .unwrap_or_default();
                format!("Battery {}%, {}", pct(self.chrome.bat.unwrap_or(0.0)), status.trim().to_lowercase())
            }
        }
    }
}

/// "Monday 23 November 2026, 18:10" for AXEL.
pub fn now_text() -> String {
    format!("{}, {}", date(), clock())
}
