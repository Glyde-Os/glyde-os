//! First-days hints: "Super + Space" shows on the screen and the dash until the drive line has been
//! opened a few times; then it goes, and the wallpaper is left alone. Counted in
//! ~/.local/state/glyde/drive-line-uses.

use std::sync::atomic::{AtomicU32, Ordering};

/// After this many openings the hint is learned.
const LEARNED_AFTER: u32 = 5;
/// u32::MAX: not read yet
static USES: AtomicU32 = AtomicU32::new(u32::MAX);

fn file() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| crate::state::home().join(".local/state"));
    base.join("glyde/drive-line-uses")
}

fn uses() -> u32 {
    let n = USES.load(Ordering::Relaxed);
    if n != u32::MAX {
        return n;
    }
    let n = std::fs::read_to_string(file()).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    USES.store(n, Ordering::Relaxed);
    n
}

/// The drive line was opened.
pub fn drive_line_used() {
    let n = uses();
    if n >= LEARNED_AFTER {
        return;
    }
    USES.store(n + 1, Ordering::Relaxed);
    let f = file();
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(f, (n + 1).to_string());
}

/// The hint isn't needed any more.
pub fn learned() -> bool {
    uses() >= LEARNED_AFTER
}
