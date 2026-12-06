//! Files in the drive line. No index is kept (memory stays low): once typing pauses, a short
//! walk of the home folder runs in a thread, shallow folders first, and stops after a time
//! limit. Results come back to the event loop; a newer query makes older walks give up.

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use smithay::reexports::calloop::{
    channel::{self, Event, Sender},
    timer::{TimeoutAction, Timer},
    EventLoop,
};

use crate::Desk;

pub const MAX_FILES: usize = 5;
const MIN_QUERY: usize = 3;
const PAUSE: Duration = Duration::from_millis(140);
const WALK_FOR: Duration = Duration::from_millis(400);
const SKIP: &[&str] = &["node_modules", "target", "__pycache__", "venv", "build", "dist", "snap", "go", "VMs", "Android", "Steam"];

pub struct Finder {
    tx: Sender<(u64, String, Vec<PathBuf>)>,
    /// the newest query's number; walks for older ones stop
    generation: Arc<AtomicU64>,
}

pub fn init(event_loop: &mut EventLoop<Desk>) -> Finder {
    let (tx, rx) = channel::channel();
    event_loop
        .handle()
        .insert_source(rx, |event, _, state: &mut Desk| {
            if let Event::Msg((gen, query, found)) = event {
                if gen != state.finder.generation.load(Ordering::Relaxed) {
                    return;
                }
                if let Some(l) = state.launcher.as_mut().filter(|l| l.query.trim() == query) {
                    l.set_files(found);
                    state.needs_redraw = true;
                }
            }
        })
        .expect("files channel");
    Finder { tx, generation: Arc::new(AtomicU64::new(0)) }
}

/// How well a file name matches: 0 starts with the query, 1 a word starts with it, 2 contains it.
pub fn score(name: &str, q: &str) -> Option<u8> {
    let n = name.to_lowercase();
    if n.starts_with(q) {
        Some(0)
    } else if n.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(q)) {
        Some(1)
    } else if n.contains(q) {
        Some(2)
    } else {
        None
    }
}

fn walk(home: &Path, q: &str, gen: u64, current: &AtomicU64) -> Vec<PathBuf> {
    let start = Instant::now();
    let mut best: Vec<(u8, usize, PathBuf)> = Vec::new();
    let mut queue = VecDeque::from([(home.to_path_buf(), 0usize)]);
    while let Some((dir, depth)) = queue.pop_front() {
        if start.elapsed() > WALK_FOR || current.load(Ordering::Relaxed) != gen {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            let Ok(kind) = e.file_type() else { continue };
            if let Some(s) = score(&name, q) {
                best.push((s, depth, e.path()));
            }
            if kind.is_dir() && depth < 8 && !SKIP.contains(&name.as_ref()) {
                queue.push_back((e.path(), depth + 1));
            }
        }
        // shallow and well-matched first; keep the list short
        if best.len() > 200 {
            best.sort_by_key(|(s, d, _)| (*s, *d));
            best.truncate(MAX_FILES * 4);
        }
    }
    best.sort_by_key(|(s, d, p)| (*s, *d, p.as_os_str().len()));
    best.into_iter().take(MAX_FILES).map(|(_, _, p)| p).collect()
}

impl Desk {
    /// After a keystroke: look for files once typing pauses.
    pub fn find_files(&mut self) {
        let Some(l) = self.launcher.as_ref().filter(|l| l.plain()) else { return };
        let q = l.query.trim().to_string();
        let gen = self.finder.generation.fetch_add(1, Ordering::Relaxed) + 1;
        if q.chars().count() < MIN_QUERY || crate::launcher::calculate(&q).is_some() {
            return;
        }
        let (tx, current) = (self.finder.tx.clone(), self.finder.generation.clone());
        let _ = self.loop_handle.insert_source(Timer::from_duration(PAUSE), move |_, _, _| {
            if current.load(Ordering::Relaxed) == gen {
                let (tx, current, q) = (tx.clone(), current.clone(), q.clone());
                std::thread::spawn(move || {
                    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return };
                    let found = walk(&home, &q.to_lowercase(), gen, &current);
                    let _ = tx.send((gen, q, found));
                });
            }
            TimeoutAction::Drop
        });
    }

    pub fn open_file(&mut self, path: &Path) {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let quoted = format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"));
        self.spawn_shell(&format!("xdg-open {quoted}"));
        self.say(&format!("Opening {name}"));
    }
}

/// "~/Work/notes" for the hint beside a file.
pub fn folder_of(path: &Path) -> String {
    let parent = path.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    match std::env::var("HOME") {
        Ok(h) if parent.starts_with(&h) => format!("~{}", &parent[h.len()..]),
        _ => parent,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn scores() {
        assert_eq!(super::score("Report-2026.pdf", "rep"), Some(0));
        assert_eq!(super::score("year_report.pdf", "rep"), Some(1));
        assert_eq!(super::score("misreported.txt", "rep"), Some(2));
        assert_eq!(super::score("notes.txt", "rep"), None);
    }
}
