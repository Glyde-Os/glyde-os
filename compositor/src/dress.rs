//! Other programs in Glyde's colours: file manager, file choosers, password windows, menus.
//! GTK reads ~/.config/gtk-{3,4}.0/gtk.css, which other desktops write too: the one found there
//! is put aside while the session runs and put back when it ends (on a signal or a panic too).

use std::{
    ffi::CString,
    io::Write,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
};

const MARK: &str = "/* Glyde, while its session runs: yours is beside this, as .before-glyde */\n";
const INI_MARK: &str = "# Glyde, while its session runs\n";

struct Worn {
    file: CString,
    aside: CString,
    /// there is one of the user's own to put back: the file is then never deleted. (A shutdown sends
    /// several signals at once: two threads may be putting back at the same time.)
    owed: AtomicBool,
}

/// for the signal handler
static WORN: OnceLock<Vec<Worn>> = OnceLock::new();

fn files(base: &Path) -> Vec<(PathBuf, String)> {
    let css = |v: u8| format!("{MARK}@import url(\"../glyde/gtk{v}.css\");\n");
    let ini = format!("{INI_MARK}[Settings]\ngtk-application-prefer-dark-theme={}\n", !crate::era::look().light as u8);
    vec![
        (base.join("gtk-4.0/gtk.css"), css(4)),
        (base.join("gtk-3.0/gtk.css"), css(3)),
        // (GTK 3 has light and dark sheets of its own below ours)
        (base.join("gtk-3.0/settings.ini"), ini),
    ]
}

fn aside(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".before-glyde");
    s.into()
}

/// (an empty one says nothing, and is what a power cut can leave of ours)
fn ours(p: &Path) -> bool {
    std::fs::read_to_string(p).is_ok_and(|s| s.trim().is_empty() || s.starts_with(MARK) || s.starts_with(INI_MARK))
}

/// Whole or not at all, also when the power goes.
fn write(p: &Path, text: &str) -> std::io::Result<()> {
    let mut new = p.as_os_str().to_owned();
    new.push(".glyde-new");
    let new = PathBuf::from(new);
    let mut f = std::fs::File::create(&new)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&new, p)
}

/// Are other programs ours to dress? Not from a Glyde inside another desktop, unless it is a test.
pub fn may() -> bool {
    crate::nested().is_none() || std::env::var_os("GLYDE_DRESS_NESTED").is_some()
}

/// The colours themselves, in Glyde's own folder.
pub fn colours(base: &Path) {
    let dir = base.join("glyde");
    let _ = std::fs::create_dir_all(&dir);
    let [r, g, b] = crate::cockpit::accent_rgb().map(|v| (v * 255.0).round() as u8);
    let accent = format!("#{r:02x}{g:02x}{b:02x}");
    // dark letters on a bright accent, light on a dark one
    let light = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
    let on = if light > 110.0 { "#0b0b0d" } else { "#ffffff" };
    for (name, sheet) in [("gtk4.css", include_str!("gtk4.css")), ("gtk3.css", include_str!("gtk3.css"))] {
        let sheet = if crate::era::on() { crate::era::recolour(sheet) } else { sheet.to_string() };
        let mut sheet = sheet.replace("ON_ACCENT", on).replace("ACCENT", &accent);
        if crate::era::on() {
            // (Glyde's own apps read the first line: glyde_ui.py)
            let l = crate::era::look();
            let hex = |c: [f32; 3]| c.iter().map(|v| format!("{:02x}", (v * 255.0).round() as u8)).collect::<String>();
            let greys = (0..=40).map(|i| hex(crate::era::grey(i as f32 / 40.0))).collect::<Vec<_>>().join(",");
            let say = format!("/* glyde-theme: {} {} {} | {} | {} */\n", crate::era::ERAS[crate::era::now()].0, if l.light { "light" } else { "dark" }, greys, l.ui, l.brand);
            sheet = say + &sheet + &format!("\nwindow, popover, dialog, tooltip {{ font-family: \"{}\", sans-serif; }}\n", l.ui);
        }
        if let Err(e) = std::fs::write(dir.join(name), sheet) {
            tracing::warn!("{name}: {e}");
        }
    }
}

pub fn put_on(base: &Path) {
    colours(base);
    let mut worn = Vec::new();
    for (file, text) in files(base) {
        if let Some(d) = file.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let there = file.symlink_metadata().is_ok();
        // a file of the user's own settings stays theirs
        if there && !ours(&file) && file.extension().is_some_and(|e| e == "ini") {
            continue;
        }
        if there && !ours(&file) {
            // a copy to keep, whatever happens to the one put aside
            let kept = base.join("glyde/kept");
            let name = file.strip_prefix(base).unwrap_or(&file).to_string_lossy().replace('/', "-");
            let copied = std::fs::create_dir_all(&kept).and_then(|_| std::fs::copy(&file, kept.join(name)));
            if let Err(e) = copied.and_then(|_| std::fs::rename(&file, aside(&file))) {
                tracing::warn!("{}: {e}", file.display());
                continue;
            }
        }
        if let Err(e) = write(&file, &text) {
            tracing::warn!("{}: {e}", file.display());
        }
        worn.push(file);
    }
    let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).ok();
    let owed = |f: &Path| aside(f).symlink_metadata().is_ok();
    for w in WORN.get().into_iter().flatten() {
        w.owed.store(owed(Path::new(std::ffi::OsStr::from_bytes(w.file.to_bytes()))), Ordering::SeqCst);
    }
    let list = worn.iter().filter_map(|f| Some(Worn { file: c(f)?, aside: c(&aside(f))?, owed: owed(f).into() })).collect();
    if WORN.set(list).is_ok() {
        extern "C" fn ended(sig: libc::c_int) {
            // Safety: open, read, close, rename, unlink, signal and raise may be called in a signal handler
            unsafe {
                for w in WORN.get().into_iter().flatten() {
                    // only what is still ours
                    let mut head = [0u8; 14];
                    let fd = libc::open(w.file.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC);
                    let n = if fd >= 0 { libc::read(fd, head.as_mut_ptr().cast(), head.len()) } else { -1 };
                    if fd >= 0 {
                        libc::close(fd);
                    }
                    if n < 14 || !(head.starts_with(b"/* Glyde") || head.starts_with(b"# Glyde")) {
                        continue;
                    }
                    if w.owed.load(Ordering::SeqCst) {
                        libc::rename(w.aside.as_ptr(), w.file.as_ptr());
                    } else {
                        libc::unlink(w.file.as_ptr());
                    }
                }
                libc::signal(sig, libc::SIG_DFL);
                libc::raise(sig);
            }
        }
        // Safety: the handler only does what handlers may
        unsafe {
            for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
                libc::signal(sig, ended as *const () as libc::sighandler_t);
            }
        }
        let before = std::panic::take_hook();
        let base = base.to_path_buf();
        std::panic::set_hook(Box::new(move |info| {
            // (a panic in a helper thread doesn't end the session)
            if std::thread::current().name() == Some("main") {
                take_off(&base);
            }
            before(info);
        }));
    }
}

pub fn take_off(base: &Path) {
    for (file, _) in files(base) {
        if !ours(&file) {
            continue;
        }
        let name = CString::new(file.as_os_str().as_bytes()).ok();
        let known = WORN.get().into_iter().flatten().find(|w| Some(&w.file) == name.as_ref());
        let owed = match known {
            Some(w) => w.owed.load(Ordering::SeqCst),
            None => aside(&file).symlink_metadata().is_ok(),
        };
        if owed {
            let _ = std::fs::rename(aside(&file), &file);
        } else {
            let _ = std::fs::remove_file(&file);
        }
    }
}

// ---- folder icons in the accent

/// Papirus' folder colour for each accent.
fn folder_colour() -> &'static str {
    let [r, g, b] = crate::cockpit::accent_rgb();
    let name = crate::cockpit::ACCENTS.iter().find(|a| a.2 == [r, g, b]).map(|a| a.0).unwrap_or("red");
    match name {
        "amber" => "orange",
        "cyan" => "cyan",
        "green" => "green",
        "violet" => "violet",
        "ice" => "bluegrey",
        "pink" => "pink",
        "gold" => "yellow",
        "lime" => "green",
        "teal" => "teal",
        "blue" => "blue",
        "magenta" => "magenta",
        _ => "red",
    }
}

const PAPIRUS: &str = "/usr/share/icons/Papirus-Dark";

/// ~/.local/share/icons/Glyde: Papirus-Dark with its folders in the accent (links to Papirus' own
/// coloured ones), everything else inherited. False when Papirus isn't there.
pub fn icons(data: &Path) -> bool {
    icons_from(Path::new(PAPIRUS), data, folder_colour())
}

fn icons_from(papirus: &Path, data: &Path, colour: &str) -> bool {
    let Ok(index) = std::fs::read_to_string(papirus.join("index.theme")) else { return false };
    let dst = data.join("icons/Glyde");
    if std::fs::read_to_string(dst.join(".colour")).is_ok_and(|c| c == colour) {
        return true;
    }
    let _ = std::fs::remove_dir_all(&dst);
    let mut dirs: Vec<String> = Vec::new();
    for size in std::fs::read_dir(papirus).into_iter().flatten().flatten() {
        if size.path().join("places").is_dir() {
            dirs.push(format!("{}/places", size.file_name().to_string_lossy()));
        }
    }
    dirs.sort();
    let mut theme = format!(
        "[Icon Theme]\nName=Glyde\nComment=Glyde's folders ({colour}) on Papirus-Dark\nInherits=Papirus-Dark,breeze-dark,hicolor\nDirectories={}\n",
        dirs.join(",")
    );
    for d in &dirs {
        // the section of that directory in Papirus' own index
        let head = format!("[{d}]");
        if let Some(at) = index.find(&format!("\n{head}\n")) {
            let rest = &index[at + 1..];
            let end = rest[head.len()..].find("\n[").map(|e| e + head.len() + 1).unwrap_or(rest.len());
            theme.push('\n');
            theme.push_str(rest[..end].trim_end());
            theme.push('\n');
        }
        let _ = std::fs::create_dir_all(dst.join(d));
        // folder-orange-download.svg -> folder-download.svg, user-orange-home.svg -> user-home.svg
        let prefix = [format!("folder-{colour}"), format!("user-{colour}")];
        for f in std::fs::read_dir(papirus.join(d)).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            let Some(p) = prefix.iter().find(|p| name.starts_with(p.as_str())) else { continue };
            let rest = &name[p.len()..];
            if !(rest.starts_with('-') || rest.starts_with('.')) {
                continue;
            }
            let plain = format!("{}{rest}", &p[..p.len() - colour.len() - 1]);
            let _ = std::os::unix::fs::symlink(f.path(), dst.join(d).join(plain));
        }
    }
    let ok = std::fs::write(dst.join("index.theme"), theme).is_ok();
    let _ = std::fs::write(dst.join(".colour"), colour);
    let _ = std::process::Command::new("gtk-update-icon-cache").args(["-q", "-f"]).arg(&dst).status();
    ok
}

/// The icon theme apps are told to use (GTK reads it from GSettings).
fn icon_theme() -> Option<String> {
    let out = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "icon-theme"]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().trim_matches('\'').to_string())
}

fn set_icon_theme(name: &str) {
    let _ = std::process::Command::new("gsettings").args(["set", "org.gnome.desktop.interface", "icon-theme", name]).status();
}

/// Glyde's folders while the session runs; the theme chosen before is kept (base/glyde/kept/icon-theme).
pub fn use_icons(base: &Path, data: &Path) {
    if !icons(data) {
        return;
    }
    let kept = base.join("glyde/kept/icon-theme");
    match icon_theme() {
        Some(t) if t == "Glyde" => {}
        Some(t) => {
            let _ = std::fs::create_dir_all(base.join("glyde/kept"));
            let _ = std::fs::write(&kept, t);
        }
        None => return,
    }
    set_icon_theme("Glyde");
}

pub fn stop_icons(base: &Path) {
    let kept = base.join("glyde/kept/icon-theme");
    if icon_theme().as_deref() == Some("Glyde") {
        set_icon_theme(std::fs::read_to_string(&kept).ok().filter(|t| !t.is_empty()).as_deref().unwrap_or("Adwaita"));
    }
}

// ---- dark, for apps that ask the system (Firefox's bar, GTK 4 and libadwaita apps, the portal)

fn colour_scheme() -> Option<String> {
    let out = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "color-scheme"]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().trim_matches('\'').to_string())
}

fn set_colour_scheme(v: &str) {
    let _ = std::process::Command::new("gsettings").args(["set", "org.gnome.desktop.interface", "color-scheme", v]).status();
}

/// Apps are told the desktop is dark while the session runs (light in a theme on paper); what was
/// chosen before is kept.
pub fn use_dark(base: &Path) {
    let want = if crate::era::look().light { "prefer-light" } else { "prefer-dark" };
    match colour_scheme() {
        Some(v) if v == want => {}
        Some(v) => {
            let kept = base.join("glyde/kept/color-scheme");
            // (between two themes it is our own that is there)
            if !kept.exists() {
                let _ = std::fs::create_dir_all(base.join("glyde/kept"));
                let _ = std::fs::write(kept, v);
            }
            set_colour_scheme(want);
        }
        None => {}
    }
}

pub fn stop_dark(base: &Path) {
    let kept = base.join("glyde/kept/color-scheme");
    if let Ok(v) = std::fs::read_to_string(&kept) {
        if !v.is_empty() && colour_scheme().is_some_and(|c| c == "prefer-dark" || c == "prefer-light") {
            set_colour_scheme(v.trim());
        }
        let _ = std::fs::remove_file(&kept);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_back_what_was_there() {
        let base = std::env::temp_dir().join(format!("glyde-dress-{}", std::process::id()));
        let css = base.join("gtk-4.0/gtk.css");
        std::fs::create_dir_all(base.join("gtk-4.0")).unwrap();
        std::fs::write(&css, "/* mine */").unwrap();
        put_on(&base);
        assert!(ours(&css) && ours(&base.join("gtk-3.0/gtk.css")));
        // again, as after a crash: the user's own is still the one put aside
        put_on(&base);
        // after a power cut: an empty file isn't taken for the user's own
        std::fs::write(&css, "").unwrap();
        put_on(&base);
        take_off(&base);
        assert_eq!(std::fs::read_to_string(&css).unwrap(), "/* mine */");
        assert_eq!(std::fs::read_to_string(base.join("glyde/kept/gtk-4.0-gtk.css")).unwrap(), "/* mine */");
        assert!(!base.join("gtk-4.0/gtk.css.glyde-new").exists());
        // somebody else puts back at the same time: the file they restored stays
        put_on(&base);
        std::fs::rename(aside(&css), base.join("elsewhere")).unwrap();
        take_off(&base);
        assert!(css.exists());
        std::fs::remove_file(&css).unwrap();
        std::fs::write(&css, "/* mine */").unwrap();
        assert!(!base.join("gtk-3.0/gtk.css").exists() && !base.join("gtk-3.0/settings.ini").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn folders_in_the_accent() {
        let base = std::env::temp_dir().join(format!("glyde-icons-{}", std::process::id()));
        let pap = base.join("pap");
        std::fs::create_dir_all(pap.join("48x48/places")).unwrap();
        std::fs::create_dir_all(pap.join("48x48/apps")).unwrap();
        std::fs::write(pap.join("index.theme"), "[Icon Theme]\nName=P\n\n[48x48/apps]\nSize=48\n\n[48x48/places]\nSize=48\nContext=Places\n").unwrap();
        for f in ["folder-orange.svg", "folder-orange-download.svg", "user-orange-home.svg", "folder-orangered.svg", "folder-red.svg"] {
            std::fs::write(pap.join("48x48/places").join(f), "x").unwrap();
        }
        assert!(icons_from(&pap, &base, "orange"));
        let dst = base.join("icons/Glyde/48x48/places");
        let mut got: Vec<String> = std::fs::read_dir(&dst).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        got.sort();
        assert_eq!(got, ["folder-download.svg", "folder.svg", "user-home.svg"]);
        assert_eq!(std::fs::read_link(dst.join("folder.svg")).unwrap(), pap.join("48x48/places/folder-orange.svg"));
        let index = std::fs::read_to_string(base.join("icons/Glyde/index.theme")).unwrap();
        assert!(index.contains("Directories=48x48/places\n") && index.contains("[48x48/places]\nSize=48\nContext=Places\n") && !index.contains("[48x48/apps]"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
