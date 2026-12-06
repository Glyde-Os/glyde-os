//! What's ahead: AXEL's timers and reminders, and the calendar if one is given. They come
//! towards you as signs beside the road (road.glsl, u_signs; the words on them in cockpit.rs),
//! and when one is due it says so in the drive line (and aloud, if AXEL speaks).
//! Timers and reminders are kept in ~/.local/state/glyde/agenda.json; the calendar is read
//! again every quarter of an hour (an .ics address or file, config `calendar`).

use std::{
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use smithay::reexports::calloop::{
    channel::{self, Event, Sender},
    timer::{TimeoutAction, Timer},
    LoopHandle,
};

use crate::Desk;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Timer,
    Reminder,
    Calendar,
}

#[derive(Clone, Debug)]
pub struct Item {
    /// when, in seconds since 1970
    pub at: i64,
    pub what: String,
    pub kind: Kind,
    /// (calendar) said five minutes before
    pub warned: bool,
    /// (calendar) the whole day: `at` is its midnight; no sign, no warning
    pub all_day: bool,
}

pub struct Agenda {
    /// timers and reminders, soonest first
    pub items: Vec<Item>,
    /// the calendar's events, two months back to a year ahead (the clock's calendar shows them)
    pub calendar: Vec<Item>,
    cal_tx: Sender<Vec<Item>>,
    cal_read: Option<(String, Instant)>,
    next_note: u32,
    /// do not disturb until then (AXEL: "quiet 30")
    pub quiet_until: Option<i64>,
}

/// How far ahead the road shows things (minutes)
const AHEAD: f32 = 180.0;
/// A calendar event is said this long before it starts
const WARN: i64 = 5 * 60;

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn file() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::state::home().join(".local/state"))
        .join("glyde/agenda.json")
}

fn load() -> Vec<Item> {
    let Ok(text) = std::fs::read_to_string(file()) else { return Vec::new() };
    let Ok(serde_json::Value::Array(xs)) = serde_json::from_str::<serde_json::Value>(&text) else { return Vec::new() };
    let mut items: Vec<Item> = xs
        .iter()
        .filter_map(|x| {
            let kind = match x["kind"].as_str()? {
                "timer" => Kind::Timer,
                _ => Kind::Reminder,
            };
            Some(Item { at: x["at"].as_i64()?, what: x["what"].as_str()?.to_string(), kind, warned: false, all_day: false })
        })
        .collect();
    items.sort_by_key(|i| i.at);
    items
}

fn save(items: &[Item]) {
    let xs: Vec<serde_json::Value> = items
        .iter()
        .map(|i| serde_json::json!({"at": i.at, "what": i.what, "kind": if i.kind == Kind::Timer { "timer" } else { "reminder" }}))
        .collect();
    let p = file();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, serde_json::Value::Array(xs).to_string());
}

pub fn tm_of(at: i64) -> libc::tm {
    let t = at as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&t, &mut tm) };
    tm
}

/// Local date and time to seconds since 1970.
pub fn local(y: i32, mo: i32, d: i32, h: i32, mi: i32, s: i32) -> Option<i64> {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = y - 1900;
    tm.tm_mon = mo - 1;
    tm.tm_mday = d;
    tm.tm_hour = h;
    tm.tm_min = mi;
    tm.tm_sec = s;
    tm.tm_isdst = -1;
    let t = unsafe { libc::mktime(&mut tm) };
    (t != -1).then_some(t as i64)
}

fn utc(y: i32, mo: i32, d: i32, h: i32, mi: i32, s: i32) -> Option<i64> {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = y - 1900;
    tm.tm_mon = mo - 1;
    tm.tm_mday = d;
    tm.tm_hour = h;
    tm.tm_min = mi;
    tm.tm_sec = s;
    let t = unsafe { libc::timegm(&mut tm) };
    (t != -1).then_some(t as i64)
}

/// "14:30", or "Tue 14:30" when it isn't today
pub fn clock(at: i64) -> String {
    let (tm, today) = (tm_of(at), tm_of(now()));
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    if (tm.tm_year, tm.tm_yday) == (today.tm_year, today.tm_yday) {
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    } else {
        format!("{} {:02}:{:02}", DAYS[tm.tm_wday.clamp(0, 6) as usize], tm.tm_hour, tm.tm_min)
    }
}

fn hm(s: &str) -> Option<(i32, i32)> {
    let (h, m) = s.split_once(':')?;
    let (h, m) = (h.parse().ok()?, m.parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some((h, m))
}

/// "2026-12-02 14:30 call mum" or "14:30 call mum" (today, or tomorrow when that's past):
/// the time and what's left.
pub fn parse_when(s: &str) -> Option<(i64, String)> {
    let mut words = s.split_whitespace();
    let first = words.next()?;
    let ymd: Vec<i32> = first.split('-').filter_map(|x| x.parse().ok()).collect();
    if ymd.len() == 3 {
        let (h, m) = hm(words.next()?)?;
        let at = local(ymd[0], ymd[1], ymd[2], h, m, 0)?;
        return Some((at, words.collect::<Vec<_>>().join(" ")));
    }
    let (h, m) = hm(first)?;
    let t = tm_of(now());
    let mut at = local(t.tm_year + 1900, t.tm_mon + 1, t.tm_mday, h, m, 0)?;
    if at <= now() {
        at += 24 * 3600;
    }
    Some((at, words.collect::<Vec<_>>().join(" ")))
}

/// Where a sign `minutes` ahead stands: nearness on the road, 0 the horizon .. 1 the bonnet
/// (past 1: gone by). The same as the road's own depth, z = 1 / (s + 0.015).
pub fn nearness(minutes: f32) -> f32 {
    1.0 / (1.0 + minutes.max(-3.0) / 4.0 + 0.0001) - 0.015
}

// ---- the calendar (.ics)

/// The events in an .ics text, from `from` to `to` (one-off ones; repeating ones only where they began).
pub fn read_ics(text: &str, from: i64, to: i64) -> Vec<Item> {
    // lines folded onto the next start with a space
    let mut lines: Vec<String> = Vec::new();
    for raw in text.lines() {
        let raw = raw.trim_end_matches('\r');
        match (raw.strip_prefix(' ').or_else(|| raw.strip_prefix('\t')), lines.last_mut()) {
            (Some(more), Some(last)) => last.push_str(more),
            _ => lines.push(raw.to_string()),
        }
    }
    let mut out = Vec::new();
    let (mut start, mut what, mut inside) = (None::<(i64, bool)>, String::new(), false);
    for l in lines {
        if l == "BEGIN:VEVENT" {
            (start, what, inside) = (None, String::new(), true);
        } else if l == "END:VEVENT" && inside {
            inside = false;
            if let Some((at, all_day)) = start {
                if (from..=to).contains(&at) && !what.is_empty() {
                    out.push(Item { at, what: what.clone(), kind: Kind::Calendar, warned: false, all_day });
                }
            }
        } else if inside {
            let Some((key, value)) = l.split_once(':') else { continue };
            let name = key.split(';').next().unwrap_or("");
            if name == "DTSTART" {
                start = ics_time(value, key.contains("VALUE=DATE") && !key.contains("DATE-TIME"));
            } else if name == "SUMMARY" {
                what = value.replace("\\,", ",").replace("\\;", ";").replace("\\n", " ").replace("\\\\", "\\");
            }
        }
    }
    out.sort_by_key(|i| i.at);
    out
}

/// 20261201T143000Z (UTC), 20261201T143000 (local); a whole day (20261201): its midnight, and true
fn ics_time(v: &str, day: bool) -> Option<(i64, bool)> {
    let n = |a: usize, b: usize| v.get(a..b)?.parse::<i32>().ok();
    if day || v.len() < 15 {
        return Some((local(n(0, 4)?, n(4, 6)?, n(6, 8)?, 0, 0, 0)?, true));
    }
    let (y, mo, d, h, mi, s) = (n(0, 4)?, n(4, 6)?, n(6, 8)?, n(9, 11)?, n(11, 13)?, n(13, 15)?);
    let at = if v.ends_with('Z') { utc(y, mo, d, h, mi, s) } else { local(y, mo, d, h, mi, s) }?;
    Some((at, false))
}

fn fetch(source: &str) -> Option<String> {
    if source.starts_with("http://") || source.starts_with("https://") || source.starts_with("webcal://") {
        let url = source.replacen("webcal://", "https://", 1);
        let out = std::process::Command::new("curl").args(["-fsSL", "--max-time", "20", &url]).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let p = source.strip_prefix("~/").map(|r| crate::state::home().join(r)).unwrap_or_else(|| PathBuf::from(source));
        std::fs::read_to_string(p).ok()
    }
}

pub fn init(handle: &LoopHandle<'static, Desk>) -> Agenda {
    let (cal_tx, rx) = channel::channel::<Vec<Item>>();
    handle
        .insert_source(rx, |e, _, state: &mut Desk| {
            if let Event::Msg(mut items) = e {
                // what was already said stays said
                for i in items.iter_mut() {
                    i.warned = state.agenda.calendar.iter().any(|o| o.warned && o.at == i.at && o.what == i.what);
                }
                state.agenda.calendar = items;
                state.needs_redraw = true;
            }
        })
        .expect("calendar channel");
    handle
        .insert_source(Timer::from_duration(Duration::from_secs(2)), |_, _, state| {
            state.agenda_tick();
            TimeoutAction::ToDuration(Duration::from_secs(1))
        })
        .expect("agenda timer");
    Agenda { items: load(), calendar: Vec::new(), cal_tx, cal_read: None, next_note: 0, quiet_until: None }
}

impl Agenda {
    /// Everything ahead, soonest first.
    pub fn ahead(&self) -> Vec<&Item> {
        let mut all: Vec<&Item> = self.items.iter().chain(self.calendar.iter().filter(|c| !c.all_day && c.at + 60 > now())).collect();
        all.sort_by_key(|i| i.at);
        all
    }

    /// The road's signs: (nearness, time, what), the nearest three within three hours.
    pub fn signs(&self) -> Vec<(f32, String, String)> {
        let t = now();
        self.ahead()
            .into_iter()
            .filter_map(|i| {
                let min = (i.at - t) as f32 / 60.0;
                (min > -3.0 && min < AHEAD).then(|| {
                    let when = match i.kind {
                        Kind::Timer => {
                            let left = (i.at - t).max(0);
                            format!("{}:{:02}", left / 60, left % 60)
                        }
                        _ => clock(i.at),
                    };
                    (nearness(min), when, i.what.clone())
                })
            })
            .take(3)
            .collect()
    }

    /// For AXEL: what's ahead, in a few words.
    pub fn text(&self) -> String {
        let t = now();
        let list: Vec<String> = self
            .ahead()
            .into_iter()
            .take(6)
            .map(|i| match i.kind {
                Kind::Timer => format!("timer \"{}\" ends in {} min", i.what, ((i.at - t) + 59) / 60),
                Kind::Reminder => format!("reminder {} \"{}\"", clock(i.at), i.what),
                Kind::Calendar => format!("calendar {} \"{}\"", clock(i.at), i.what),
            })
            .collect();
        if list.is_empty() { "nothing".into() } else { list.join("; ") }
    }
}

impl Desk {
    pub fn agenda_add(&mut self, kind: Kind, at: i64, what: &str) {
        let what = if what.trim().is_empty() { if kind == Kind::Timer { "Timer" } else { "Reminder" } } else { what.trim() };
        self.agenda.items.push(Item { at, what: what.to_string(), kind, warned: false, all_day: false });
        self.agenda.items.sort_by_key(|i| i.at);
        save(&self.agenda.items);
        self.needs_redraw = true;
    }

    /// Timers and reminders whose words contain `words` ("all": every one). How many went.
    pub fn agenda_forget(&mut self, words: &str) -> usize {
        let w = words.trim().to_lowercase();
        let before = self.agenda.items.len();
        self.agenda.items.retain(|i| !(w == "all" || w.is_empty() || i.what.to_lowercase().contains(&w)));
        save(&self.agenda.items);
        self.needs_redraw = true;
        before - self.agenda.items.len()
    }

    /// Do not disturb for `minutes` (then it goes off by itself); None: on until switched off.
    pub fn quiet(&mut self, minutes: Option<i64>) {
        self.config.dnd = true;
        self.agenda.quiet_until = minutes.map(|m| now() + m * 60);
        self.config.save();
        self.needs_redraw = true;
    }

    fn agenda_tick(&mut self) {
        let t = now();
        // apps that announce their name late still get their seats
        self.apply_seat_plan();
        // the calendar, read again now and then
        let source = self.config.calendar.trim().to_string();
        let due = match &self.agenda.cal_read {
            Some((s, at)) => *s != source || at.elapsed() > Duration::from_secs(15 * 60),
            None => true,
        };
        if due {
            self.agenda.cal_read = Some((source.clone(), Instant::now()));
            if source.is_empty() {
                self.agenda.calendar.clear();
            } else {
                let tx = self.agenda.cal_tx.clone();
                std::thread::spawn(move || match fetch(&source) {
                    Some(text) => {
                        let _ = tx.send(read_ics(&text, now() - 62 * 86400, now() + 400 * 86400));
                    }
                    None => tracing::info!("calendar: couldn't be read"),
                });
            }
        }
        // quiet time is over
        if self.agenda.quiet_until.is_some_and(|u| t >= u) {
            self.agenda.quiet_until = None;
            self.config.dnd = false;
            self.config.save();
            self.say("Do not disturb is off again");
        }
        // due
        let (due, keep): (Vec<Item>, Vec<Item>) = std::mem::take(&mut self.agenda.items).into_iter().partition(|i| i.at <= t);
        self.agenda.items = keep;
        if !due.is_empty() {
            save(&self.agenda.items);
        }
        for i in due {
            let line = match i.kind {
                Kind::Timer => format!("Time's up: {}", i.what),
                _ => i.what.clone(),
            };
            self.agenda_alarm(&line);
        }
        let mut soon = Vec::new();
        for c in self.agenda.calendar.iter_mut() {
            if !c.all_day && !c.warned && c.at - t <= WARN && c.at > t - 60 {
                c.warned = true;
                soon.push(format!("In {} min: {}", ((c.at - t).max(0) + 59) / 60, c.what));
            }
        }
        for s in soon {
            self.agenda_alarm(&s);
        }
        // the signs move: a timer's minutes count down on its sign
        if !self.agenda.signs().is_empty() {
            self.needs_redraw = true;
        }
    }

    /// Said in the drive line (even when quiet: it was asked for), and aloud if AXEL speaks.
    fn agenda_alarm(&mut self, line: &str) {
        self.agenda.next_note += 1;
        let note = crate::notify::Note {
            id: 0x4000_0000 + self.agenda.next_note,
            app: "AXEL".into(),
            summary: line.to_string(),
            body: String::new(),
            critical: true,
            default_action: false,
            at: Instant::now(),
        };
        self.note_arrived(note, 0);
        if self.config.axel_voice != "off" {
            self.voice.speak(line);
        }
        self.chrome.notify();
        self.needs_redraw = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_calendar() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:20261201T143000Z\r\nSUMMARY:Call\\, then\r\n  lunch\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261201\r\nSUMMARY:All day\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let at = utc(2026, 12, 1, 14, 30, 0).unwrap();
        let items = read_ics(ics, at - 86400, at + 10);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].what, "All day");
        assert!(items[0].all_day);
        assert_eq!(items[0].at, local(2026, 12, 1, 0, 0, 0).unwrap());
        assert_eq!(items[1].what, "Call, then lunch");
        assert_eq!(items[1].at, at);
        assert!(!items[1].all_day);
    }

    #[test]
    fn times() {
        let (at, rest) = parse_when("2027-01-05 09:15 dentist").unwrap();
        assert_eq!(rest, "dentist");
        assert_eq!(at, local(2027, 1, 5, 9, 15, 0).unwrap());
        let (at, _) = parse_when("23:59 x").unwrap();
        assert!(at > now() && at - now() <= 24 * 3600);
        assert!(parse_when("25:00 x").is_none());
    }

    #[test]
    fn signs_come_closer() {
        assert!(nearness(180.0) < 0.03);
        assert!(nearness(10.0) > nearness(30.0));
        assert!(nearness(0.0) > 0.95);
        assert!(nearness(-2.0) > 1.0);
    }
}
