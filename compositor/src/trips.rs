//! Trips: a set of apps in their seats, saved under a name ("work": Firefox driving, Notes
//! beside it, quiet) and set off on again in one go, from AXEL ("start the work trip") or
//! the drive line. The drive itself is remembered as it goes, so at the next login the apps
//! come back in their seats (config `resume`).
//! Trips are kept in ~/.config/glyde/trips.json, the last drive in ~/.local/state/glyde.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use smithay::reexports::calloop::{
    timer::{TimeoutAction, Timer},
    LoopHandle,
};

use crate::Desk;

#[derive(Clone, Debug, PartialEq)]
pub struct Trip {
    pub name: String,
    /// (app id, how to start it)
    pub apps: Vec<(String, String)>,
    /// which of them sits where
    pub driver: Option<usize>,
    pub passenger: Option<usize>,
    pub quiet: bool,
}

/// Remembering finds nothing open this many times in a row (20 s apart) before it believes it
const EMPTY_TICKS: u32 = 2;
static EMPTY_SEEN: AtomicU32 = AtomicU32::new(0);

/// How long arriving apps are waited for, to be seated
const WAIT: Duration = Duration::from_secs(90);

fn trips_file() -> PathBuf {
    crate::config::folder().join("glyde/trips.json")
}

fn last_file() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::state::home().join(".local/state"))
        .join("glyde/last-drive.json")
}

fn to_json(t: &Trip) -> serde_json::Value {
    serde_json::json!({
        "name": t.name,
        "apps": t.apps.iter().map(|(id, start)| serde_json::json!({"id": id, "start": start})).collect::<Vec<_>>(),
        "driver": t.driver,
        "passenger": t.passenger,
        "quiet": t.quiet,
    })
}

fn from_json(v: &serde_json::Value) -> Option<Trip> {
    let apps = v["apps"]
        .as_array()?
        .iter()
        .filter_map(|a| Some((a["id"].as_str()?.to_string(), a["start"].as_str()?.to_string())))
        .collect();
    Some(Trip {
        name: v["name"].as_str()?.to_string(),
        apps,
        driver: v["driver"].as_u64().map(|x| x as usize),
        passenger: v["passenger"].as_u64().map(|x| x as usize),
        quiet: v["quiet"].as_bool().unwrap_or(false),
    })
}

fn read(path: &PathBuf) -> Vec<Trip> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(serde_json::Value::Array(xs)) => xs.iter().filter_map(from_json).collect(),
        Ok(v) => from_json(&v).into_iter().collect(),
        Err(_) => Vec::new(),
    }
}

fn write(path: &PathBuf, v: serde_json::Value) {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    // written beside, then moved: never half a file
    let part = path.with_extension("part");
    if std::fs::write(&part, v.to_string()).is_ok() {
        let _ = std::fs::rename(&part, path);
    }
}

pub fn all() -> Vec<Trip> {
    read(&trips_file())
}

pub fn names() -> Vec<String> {
    all().into_iter().map(|t| t.name).collect()
}

fn find(name: &str) -> Option<Trip> {
    let n = name.trim().to_lowercase();
    let trips = all();
    trips
        .iter()
        .find(|t| t.name.to_lowercase() == n)
        .or_else(|| trips.iter().find(|t| t.name.to_lowercase().contains(&n) || n.contains(&t.name.to_lowercase())))
        .cloned()
}

pub fn init(handle: &LoopHandle<'static, Desk>) {
    // a moment after the start: the last drive comes back
    handle
        .insert_source(Timer::from_duration(Duration::from_secs(3)), |_, _, state| {
            state.resume_drive();
            TimeoutAction::Drop
        })
        .expect("resume timer");
    // and from then on, it's remembered as it goes
    handle
        .insert_source(Timer::from_duration(Duration::from_secs(20)), |_, _, state| {
            state.remember_drive();
            TimeoutAction::ToDuration(Duration::from_secs(20))
        })
        .expect("drive timer");
}

impl Desk {
    /// The gear whose app is `want`: its app id, or its name ("firefox", "notes", "os.glyde.Notes").
    pub fn gear_find(&self, want: &str) -> Option<usize> {
        let w = want.trim().to_lowercase();
        if w.is_empty() {
            return None;
        }
        let names = self.gear_names();
        let ids: Vec<String> = self.gears.iter().map(|g| crate::cockpit::window_app_id(g).to_lowercase()).collect();
        let exact = ids.iter().position(|id| *id == w).or_else(|| names.iter().position(|n| n.to_lowercase() == w));
        exact.or_else(|| {
            (0..ids.len()).find(|&i| ids[i].rsplit('.').next() == Some(w.as_str()) || names[i].to_lowercase().contains(&w) || ids[i].contains(&w))
        })
    }

    /// AXEL: "pair firefox | notes": these two side by side, the first driving; opened if they aren't.
    pub fn seat_apps(&mut self, driver: &str, passenger: Option<&str>) {
        for name in std::iter::once(driver).chain(passenger) {
            if self.gear_find(name).is_none() {
                self.launch_by_name(name);
            }
        }
        self.seat_plan = Some((driver.to_string(), passenger.map(str::to_string), Instant::now()));
        self.apply_seat_plan();
    }

    /// Seat the apps waited for, once they're all here (called as apps arrive, and every second).
    pub fn apply_seat_plan(&mut self) {
        let Some((driver, passenger, since)) = self.seat_plan.clone() else { return };
        if since.elapsed() > WAIT {
            self.seat_plan = None;
            return;
        }
        let Some(d) = self.gear_find(&driver) else { return };
        let p = match &passenger {
            Some(name) => match self.gear_find(name) {
                // (the same app asked for twice: it drives alone)
                Some(p) if p == d => None,
                Some(p) => Some(p),
                None => return,
            },
            None => None,
        };
        self.seat_plan = None;
        self.home = false;
        self.current = d;
        self.passenger = p;
        self.focus_right = false;
        self.configure_all();
        self.show_current();
        self.chrome.sweep();
        self.needs_redraw = true;
    }

    /// What's open now, as a trip (terminals too, or not: a fresh shell isn't the one left).
    fn this_drive(&self, name: &str, terminals: bool) -> Trip {
        let mut apps: Vec<(String, String)> = Vec::new();
        let mut at = vec![None; self.gears.len()];
        for (i, g) in self.gears.iter().enumerate() {
            let id = crate::cockpit::window_app_id(g);
            if id.is_empty() || (!terminals && crate::cockpit::is_terminal(&id)) {
                continue;
            }
            if let Some(k) = apps.iter().position(|(a, _)| *a == id) {
                at[i] = Some(k);
                continue;
            }
            let Some(start) = crate::appicons::start_command(&id) else { continue };
            at[i] = Some(apps.len());
            apps.push((id, start));
        }
        let passenger = self.passenger.and_then(|p| at.get(p).copied().flatten());
        let driver = at.get(self.current).copied().flatten();
        Trip { name: name.to_string(), apps, driver, passenger: passenger.filter(|p| Some(*p) != driver), quiet: self.config.dnd }
    }

    pub fn trip_save(&mut self, name: &str) {
        let name = if name.trim().is_empty() { "Trip".to_string() } else { name.trim().to_string() };
        let trip = self.this_drive(&name, true);
        if trip.apps.is_empty() {
            return self.say("Nothing open to save as a trip");
        }
        let mut trips = all();
        trips.retain(|t| !t.name.eq_ignore_ascii_case(&name));
        let list: Vec<String> = trip.apps.iter().map(|(id, _)| id.rsplit('.').next().unwrap_or(id).to_string()).collect();
        trips.push(trip);
        write(&trips_file(), serde_json::Value::Array(trips.iter().map(to_json).collect()));
        self.say(&format!("Trip \u{201c}{name}\u{201d} saved: {}", list.join(", ")));
    }

    pub fn trip_forget(&mut self, name: &str) {
        let Some(t) = find(name) else { return self.say(&format!("No trip called \u{201c}{}\u{201d}", name.trim())) };
        let trips: Vec<Trip> = all().into_iter().filter(|x| x.name != t.name).collect();
        write(&trips_file(), serde_json::Value::Array(trips.iter().map(to_json).collect()));
        self.say(&format!("Trip \u{201c}{}\u{201d} forgotten", t.name));
    }

    pub fn trip_start(&mut self, name: &str) {
        match find(name) {
            Some(t) => {
                self.say(&format!("Off on the \u{201c}{}\u{201d} trip", t.name));
                self.trip_go(&t);
            }
            None => self.say(&format!("No trip called \u{201c}{}\u{201d}", name.trim())),
        }
    }

    /// Open what isn't open yet, then seat them as they were.
    fn trip_go(&mut self, t: &Trip) {
        for (id, start) in &t.apps {
            if self.gear_find(id).is_none() {
                tracing::info!("trip {}: {start}", t.name);
                self.spawn_shell(start);
            }
        }
        let id = |k: Option<usize>| k.and_then(|k| t.apps.get(k)).map(|(id, _)| id.clone());
        if let Some(d) = id(t.driver) {
            self.seat_plan = Some((d, id(t.passenger), Instant::now()));
            self.apply_seat_plan();
        }
        if t.quiet && !self.config.dnd {
            self.quiet(None);
        }
    }

    /// Every 20 s: what's open, for the next login. Nothing open is believed only when it lasts
    /// (`EMPTY_TICKS` looks): a shutdown started elsewhere closes the apps one by one, and that
    /// isn't the drive to come back to. Glyde's own leaving remembers first (`remember_drive_now`).
    fn remember_drive(&mut self) {
        if crate::nested().is_some() {
            return;
        }
        // (terminals aren't brought back: what ran in them is gone)
        let t = self.this_drive("last drive", false);
        if t.apps.is_empty() {
            // (just after the login a drive brought back is still arriving: not empty yet)
            if self.start_time.elapsed() < WAIT || self.seat_plan.as_ref().is_some_and(|p| p.2.elapsed() < WAIT) {
                return;
            }
            let n = EMPTY_SEEN.fetch_add(1, Ordering::Relaxed) + 1;
            if n >= EMPTY_TICKS && self.last_drive.is_some() {
                self.forget_drive();
            }
            return;
        }
        EMPTY_SEEN.store(0, Ordering::Relaxed);
        if self.last_drive.as_ref() != Some(&t) {
            write(&last_file(), to_json(&t));
            self.last_drive = Some(t);
        }
    }

    /// Logging out, restarting, shutting down: what's open now is the drive to come back to,
    /// nothing included.
    pub fn remember_drive_now(&mut self) {
        if crate::nested().is_some() {
            return;
        }
        let t = self.this_drive("last drive", false);
        if t.apps.is_empty() {
            self.forget_drive();
        } else {
            write(&last_file(), to_json(&t));
            self.last_drive = Some(t);
        }
    }

    fn forget_drive(&mut self) {
        let _ = std::fs::remove_file(last_file());
        self.last_drive = None;
    }

    fn resume_drive(&mut self) {
        if !self.config.resume || !self.gears.is_empty() || crate::nested().is_some() {
            return;
        }
        let Some(t) = read(&last_file()).into_iter().next() else { return };
        // (a drive remembered before terminals were left out)
        let t = without_terminals(t);
        if t.apps.is_empty() {
            return;
        }
        self.last_drive = Some(t.clone());
        self.say("Back where you left off");
        self.trip_go(&t);
    }
}

fn without_terminals(t: Trip) -> Trip {
    let keep: Vec<usize> = (0..t.apps.len()).filter(|&i| !crate::cockpit::is_terminal(&t.apps[i].0)).collect();
    let at = |k: Option<usize>| k.and_then(|k| keep.iter().position(|&i| i == k));
    Trip { apps: keep.iter().map(|&i| t.apps[i].clone()).collect(), driver: at(t.driver), passenger: at(t.passenger), ..t }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trip_reads_back() {
        let t = Trip { name: "work".into(), apps: vec![("firefox".into(), "firefox".into()), ("os.glyde.Notes".into(), "glyde-notes".into())], driver: Some(0), passenger: Some(1), quiet: true };
        assert_eq!(from_json(&to_json(&t)), Some(t));
    }
}
