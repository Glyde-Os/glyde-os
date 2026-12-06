//! The clock's calendar: a click on the clock on the dash opens a month above it, in the
//! dash's glass. Days with something on (the calendar, AXEL's reminders and timers) have a
//! dot; below the month, what's on the day picked (today at first). Arrows or the wheel turn
//! the months, a click on the month's name comes back to today; Esc or a click elsewhere
//! closes it. The keys: arrows move the day, Page Up/Down the month.

use std::time::Instant;

use smithay::utils::{Logical, Point};

use crate::{
    agenda::{Agenda, Kind},
    cockpit::{self, inflate, mix, red, red_dim, red_edge, Align, Chrome, Frame, Gauge, Layout, Rect, Rgba, GLASS, GLASS2, LINE, T_DIM, T_FAINT, T_TEXT},
    text::{Face, Text},
    Desk,
};

pub type Day = (i32, i32, i32);

pub struct Cal {
    /// the month shown (year, month 1..12)
    pub month: (i32, i32),
    /// the day whose things are listed
    pub picked: Day,
    pub hover: Option<Hit>,
    /// the wheel's part of a notch
    wheel: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Prev,
    Next,
    Title,
    Day(Day),
    /// on the panel, nothing in particular
    Panel,
}

#[derive(Clone, Copy, Debug)]
pub enum Key {
    Close,
    Day(i32),
    Month(i32),
    Today,
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

// ---- the panel's measures
const PAD: i32 = 16;
const WEEK_W: i32 = 24;
const CELL_W: i32 = 36;
const CELL_H: i32 = 32;
const W: i32 = PAD + WEEK_W + 7 * CELL_W + PAD;
const HEAD_H: i32 = 48;
const NAMES_H: i32 = 22;
const LIST_ROWS: i32 = 4;
const ROW_H: i32 = 22;
const H: i32 = HEAD_H + NAMES_H + 6 * CELL_H + 18 + 26 + LIST_ROWS * ROW_H + 12;

// ---- days, by plain arithmetic

fn leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn days_in(y: i32, m: i32) -> i32 {
    match m {
        2 if leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// 0 Monday .. 6 Sunday
pub fn weekday(y: i32, m: i32, d: i32) -> i32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    let sunday0 = (y + y / 4 - y / 100 + y / 400 + T[(m - 1) as usize] + d).rem_euclid(7);
    (sunday0 + 6) % 7
}

fn day_of_year(y: i32, m: i32, d: i32) -> i32 {
    (1..m).map(|k| days_in(y, k)).sum::<i32>() + d
}

fn iso_weeks(y: i32) -> i32 {
    let p = |y: i32| (y + y / 4 - y / 100 + y / 400).rem_euclid(7);
    if p(y) == 4 || p(y - 1) == 3 { 53 } else { 52 }
}

/// The ISO week number (weeks start on Monday; week 1 holds the year's first Thursday).
pub fn iso_week(y: i32, m: i32, d: i32) -> i32 {
    let w = (day_of_year(y, m, d) - (weekday(y, m, d) + 1) + 10) / 7;
    if w < 1 {
        iso_weeks(y - 1)
    } else if w > iso_weeks(y) {
        1
    } else {
        w
    }
}

/// The day `n` days after `day` (before, when negative).
pub fn add_days((mut y, mut m, mut d): Day, n: i32) -> Day {
    d += n;
    while d < 1 {
        (y, m) = shift_month((y, m), -1);
        d += days_in(y, m);
    }
    while d > days_in(y, m) {
        d -= days_in(y, m);
        (y, m) = shift_month((y, m), 1);
    }
    (y, m, d)
}

pub fn shift_month((y, m): (i32, i32), n: i32) -> (i32, i32) {
    let k = y * 12 + (m - 1) + n;
    (k.div_euclid(12), k.rem_euclid(12) + 1)
}

pub fn today() -> Day {
    day_of(crate::agenda::now())
}

fn day_of(at: i64) -> Day {
    let tm = crate::agenda::tm_of(at);
    (tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday)
}

/// The 42 days of the month's grid (six weeks from the Monday on or before the 1st).
fn grid((y, m): (i32, i32)) -> Vec<Day> {
    let first = add_days((y, m, 1), -weekday(y, m, 1));
    (0..42).map(|i| add_days(first, i)).collect()
}

// ---- where things are

/// The panel, above (or below, the dash on top) the clock, its right edge near the clock's.
pub fn panel(text: &Text, l: &Layout, chrome: &Chrome) -> Option<Rect> {
    let (_, clock) = cockpit::instruments(text, l, chrome).into_iter().find(|(g, _)| *g == Gauge::Clock)?;
    let x = (clock.loc.x + clock.size.w + 40 - W).clamp(8, (l.size.w - 8 - W).max(8));
    let y = if l.top { l.dash.loc.y + l.dash.size.h + 10 } else { l.dash.loc.y - 10 - H };
    Some(Rect::new((x, y).into(), (W, H).into()))
}

fn arrows(p: Rect) -> (Rect, Rect) {
    let y = p.loc.y + 12;
    let next = Rect::new((p.loc.x + p.size.w - PAD - 26, y).into(), (26, 26).into());
    let prev = Rect::new((next.loc.x - 4 - 26, y).into(), (26, 26).into());
    (prev, next)
}

fn title_rect(p: Rect) -> Rect {
    Rect::new((p.loc.x + PAD - 4, p.loc.y + 10).into(), (W - 2 * PAD - 60, 30).into())
}

fn cell(p: Rect, i: usize) -> Rect {
    let (row, col) = (i as i32 / 7, i as i32 % 7);
    Rect::new((p.loc.x + PAD + WEEK_W + col * CELL_W, p.loc.y + HEAD_H + NAMES_H + row * CELL_H).into(), (CELL_W, CELL_H).into())
}

pub fn hit(cal: &Cal, p: Rect, pos: Point<i32, Logical>) -> Option<Hit> {
    if !p.contains(pos) {
        return None;
    }
    let (prev, next) = arrows(p);
    if inflate(prev, 2).contains(pos) {
        return Some(Hit::Prev);
    }
    if inflate(next, 2).contains(pos) {
        return Some(Hit::Next);
    }
    if title_rect(p).contains(pos) {
        return Some(Hit::Title);
    }
    let days = grid(cal.month);
    Some((0..42).find(|&i| cell(p, i).contains(pos)).map(|i| Hit::Day(days[i])).unwrap_or(Hit::Panel))
}

// ---- drawing

/// What's on `day`: (time, what, colour), the whole-day ones first.
fn on_day(agenda: &Agenda, day: Day) -> Vec<(String, String, Rgba)> {
    let mut all: Vec<_> = agenda.items.iter().chain(agenda.calendar.iter()).filter(|i| day_of(i.at) == day).collect();
    all.sort_by_key(|i| (!i.all_day, i.at));
    all.into_iter()
        .map(|i| {
            let tm = crate::agenda::tm_of(i.at);
            let when = if i.all_day { "all day".to_string() } else { format!("{:02}:{:02}", tm.tm_hour, tm.tm_min) };
            let colour = if i.kind == Kind::Calendar { red() } else { cockpit::AMBER };
            (when, i.what.clone(), colour)
        })
        .collect()
}

pub fn paint(f: &mut Frame, cal: &Cal, agenda: &Agenda, p: Rect, has_calendar: bool) {
    let text = f.text;
    let now = today();
    let (y, m) = cal.month;
    let on = |h: Hit| cal.hover == Some(h);

    // the month, and the arrows
    let title = format!("{} {}", MONTHS[(m - 1) as usize], y);
    f.label(title, p.loc.x + PAD, p.loc.y + 25, 15.0, T_TEXT, Face::Ui, Align::Left);
    if (y, m) != (now.0, now.1) && on(Hit::Title) {
        let tw = text.width(&format!("{} {}", MONTHS[(m - 1) as usize], y), 15.0, Face::Ui);
        f.label("TODAY", p.loc.x + PAD + tw + 10, p.loc.y + 26, 9.0, T_FAINT, Face::Brand, Align::Left);
    }
    let (prev, next) = arrows(p);
    for (r, h, back) in [(prev, Hit::Prev, true), (next, Hit::Next, false)] {
        let ink = if on(h) { T_TEXT } else { T_DIM };
        // a chevron of two short strokes, drawn as small squares
        let (cx, cy) = (r.loc.x + 13, r.loc.y + 13);
        for k in 0..5 {
            let dx = if back { 2 - k } else { k - 2 };
            for s in [-1, 1] {
                let y = cy + s * (4 - k);
                f.push(cockpit::Draw::Solid(Rect::new((cx + dx - 1, y - 1).into(), (2, 2).into()), [ink[0], ink[1], ink[2], 1.0]));
            }
        }
        if on(h) {
            f.push(cockpit::Draw::Round(r, 6, GLASS2));
        }
    }

    // the weekdays' names, and the weeks' numbers down the left
    let names_y = p.loc.y + HEAD_H + NAMES_H / 2 - 2;
    f.label("WK", p.loc.x + PAD + WEEK_W / 2 - 4, names_y, 8.0, T_FAINT, Face::Brand, Align::Center);
    for (i, n) in DAYS.iter().enumerate() {
        let x = p.loc.x + PAD + WEEK_W + i as i32 * CELL_W + CELL_W / 2;
        let short: String = n.chars().take(2).collect::<String>().to_uppercase();
        f.label(short, x, names_y, 9.0, if i >= 5 { T_FAINT } else { T_DIM }, Face::Brand, Align::Center);
    }

    let marked: std::collections::HashSet<Day> = agenda.items.iter().chain(agenda.calendar.iter()).map(|i| day_of(i.at)).collect();
    let days = grid(cal.month);
    for (i, &day) in days.iter().enumerate() {
        let r = cell(p, i);
        let (cx, cy) = (r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2);
        if i % 7 == 0 {
            f.label(iso_week(day.0, day.1, day.2).to_string(), p.loc.x + PAD + WEEK_W / 2 - 4, cy - 1, 9.0, T_FAINT, Face::Brand, Align::Center);
        }
        let this_month = (day.0, day.1) == cal.month;
        let is_today = day == now;
        let picked = day == cal.picked;
        let ink = if is_today {
            cockpit::t_red()
        } else if !this_month {
            [0.3, 0.29, 0.28]
        } else if i % 7 >= 5 {
            T_DIM
        } else {
            T_TEXT
        };
        f.label(day.2.to_string(), cx, cy - 2, 13.0, ink, Face::Ui, Align::Center);
        if marked.contains(&day) {
            let c = if this_month { red() } else { mix(GLASS, red(), 0.4) };
            f.push(cockpit::Draw::Round(Rect::new((cx - 2, cy + 8).into(), (4, 4).into()), 2, c));
        }
        let spot = Rect::new((cx - 15, cy - 14).into(), (30, 28).into());
        if is_today {
            f.push(cockpit::Draw::Round(inflate(spot, -1), 7, red_dim()));
            if picked {
                f.push(cockpit::Draw::Round(spot, 8, red_edge()));
            }
        } else if picked {
            f.push(cockpit::Draw::Round(inflate(spot, -1), 7, GLASS2));
            f.push(cockpit::Draw::Round(spot, 8, red_edge()));
        } else if on(Hit::Day(day)) {
            f.push(cockpit::Draw::Round(spot, 8, GLASS2));
        }
    }

    // a thin line, then what's on the picked day
    let line_y = p.loc.y + HEAD_H + NAMES_H + 6 * CELL_H + 9;
    f.push(cockpit::Draw::Solid(Rect::new((p.loc.x + PAD, line_y).into(), (W - 2 * PAD, 1).into()), LINE));
    let (py, pm, pd) = cal.picked;
    let head = if cal.picked == now {
        format!("TODAY, {} {} {}", DAYS[weekday(py, pm, pd) as usize].to_uppercase(), pd, MONTHS[(pm - 1) as usize].to_uppercase())
    } else {
        format!("{} {} {}", DAYS[weekday(py, pm, pd) as usize].to_uppercase(), pd, MONTHS[(pm - 1) as usize].to_uppercase())
    };
    let head_y = line_y + 17;
    f.label(head, p.loc.x + PAD, head_y, 9.0, T_FAINT, Face::Brand, Align::Left);
    let list = on_day(agenda, cal.picked);
    let row0 = head_y + 24;
    if list.is_empty() {
        let hint = if has_calendar { "Nothing planned" } else { "Nothing planned.  Tell AXEL \u{201c}my calendar is \u{2026}\u{201d}" };
        let hint = cockpit::fit(text, hint, 12.0, Face::Ui, W - 2 * PAD);
        f.label(hint, p.loc.x + PAD, row0, 12.0, T_FAINT, Face::Ui, Align::Left);
    }
    let more = list.len() as i32 - LIST_ROWS;
    for (k, (when, what, colour)) in list.iter().take(LIST_ROWS as usize).enumerate() {
        let yc = row0 + k as i32 * ROW_H;
        if k as i32 == LIST_ROWS - 1 && more > 0 {
            f.label(format!("and {} more", more + 1), p.loc.x + PAD + 14, yc, 12.0, T_FAINT, Face::Ui, Align::Left);
            break;
        }
        f.push(cockpit::Draw::Round(Rect::new((p.loc.x + PAD, yc - 3).into(), (6, 6).into()), 3, *colour));
        f.label(when.clone(), p.loc.x + PAD + 14, yc, 12.0, T_DIM, Face::Ui, Align::Left);
        let x = p.loc.x + PAD + 14 + 62;
        let what = cockpit::fit(text, what, 13.0, Face::Ui, p.loc.x + W - PAD - x);
        f.label(what, x, yc, 13.0, T_TEXT, Face::Ui, Align::Left);
    }

    f.push(cockpit::Draw::Round(p, 12, GLASS));
    f.push(cockpit::Draw::Round(inflate(p, 1), 13, LINE));
}

// ---- the desk's side

impl Desk {
    pub fn toggle_calendar(&mut self) {
        if self.calendar.take().is_none() {
            self.close_launcher();
            let t = today();
            self.calendar = Some(Cal { month: (t.0, t.1), picked: t, hover: None, wheel: 0.0 });
            self.chrome.calendar_at = Instant::now();
        }
        self.needs_redraw = true;
    }

    pub fn close_calendar(&mut self) {
        if self.calendar.take().is_some() {
            self.needs_redraw = true;
        }
    }

    fn calendar_panel(&self) -> Option<Rect> {
        panel(&self.text, &self.layout, &self.chrome)
    }

    /// A click: true when it was the calendar's.
    pub fn calendar_click(&mut self, pos: Point<i32, Logical>) -> bool {
        let Some(p) = self.calendar_panel() else { return false };
        let Some(cal) = self.calendar.as_mut() else { return false };
        let Some(h) = hit(cal, p, pos) else { return false };
        match h {
            Hit::Prev => cal.month = shift_month(cal.month, -1),
            Hit::Next => cal.month = shift_month(cal.month, 1),
            Hit::Title => {
                let t = today();
                (cal.month, cal.picked) = ((t.0, t.1), t);
            }
            Hit::Day(d) => {
                cal.picked = d;
                cal.month = (d.0, d.1);
            }
            Hit::Panel => {}
        }
        self.needs_redraw = true;
        true
    }

    /// The pointer moved: what it is over, lit.
    pub fn calendar_hover(&mut self, pos: Point<i32, Logical>) {
        let Some(p) = self.calendar_panel() else { return };
        let Some(cal) = self.calendar.as_mut() else { return };
        let h = hit(cal, p, pos);
        if h != cal.hover {
            cal.hover = h;
            self.needs_redraw = true;
        }
    }

    /// The wheel over the calendar turns the months; true when it was over it.
    pub fn calendar_wheel(&mut self, pos: Point<i32, Logical>, notches: f32) -> bool {
        let Some(p) = self.calendar_panel() else { return false };
        let Some(cal) = self.calendar.as_mut() else { return false };
        if !p.contains(pos) {
            return false;
        }
        cal.wheel += notches;
        let n = cal.wheel.trunc();
        if n != 0.0 {
            cal.wheel -= n;
            cal.month = shift_month(cal.month, n as i32);
            self.needs_redraw = true;
        }
        true
    }

    pub fn calendar_key(&mut self, k: Key) {
        let Some(cal) = self.calendar.as_mut() else { return };
        match k {
            Key::Close => return self.close_calendar(),
            Key::Day(n) => {
                cal.picked = add_days(cal.picked, n);
                cal.month = (cal.picked.0, cal.picked.1);
            }
            Key::Month(n) => {
                let (y, m) = shift_month((cal.picked.0, cal.picked.1), n);
                cal.picked = (y, m, cal.picked.2.min(days_in(y, m)));
                cal.month = (y, m);
            }
            Key::Today => {
                let t = today();
                (cal.month, cal.picked) = ((t.0, t.1), t);
            }
        }
        self.needs_redraw = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weekdays_and_weeks() {
        assert_eq!(weekday(2026, 12, 2), 2); // a Wednesday
        assert_eq!(weekday(2024, 2, 29), 3); // a Thursday
        assert_eq!(weekday(2000, 1, 1), 5); // a Saturday
        assert_eq!(iso_week(2026, 12, 2), 49);
        assert_eq!(iso_week(2021, 1, 3), 53); // still 2020's last week
        assert_eq!(iso_week(2024, 12, 30), 1); // already 2025's first
        assert_eq!(iso_week(2026, 1, 1), 1);
    }

    #[test]
    fn days_move() {
        assert_eq!(add_days((2026, 12, 31), 1), (2027, 1, 1));
        assert_eq!(add_days((2024, 3, 1), -1), (2024, 2, 29));
        assert_eq!(shift_month((2026, 1), -1), (2025, 12));
        assert_eq!(shift_month((2026, 12), 13), (2028, 1));
        let g = grid((2026, 12));
        assert_eq!(g[0], (2026, 11, 30)); // the Monday before the 1st
        assert_eq!(g[2], (2026, 12, 2));
        assert_eq!(g.len(), 42);
    }
}
