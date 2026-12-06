//! Names this desktop had before: what was set under one of them comes along (copied, the old
//! stays), and what a crashed session of one left in the GTK folders is put back.

use std::path::Path;

/// (as written, as in paths), newest first. Add a name here when Glyde is renamed again.
pub const NAMES: &[(&str, &str)] = &[
    ("Lowbeam", "lowbeam"),
    ("Nightdrive", "nightdrive"),
];

/// Settings, programs to start and the lock's look, once: when there are none under this name.
pub fn bring(base: &Path) {
    let now = base.join("glyde");
    if now.join("glyde.conf").exists() {
        return;
    }
    let Some((name, id)) = NAMES.iter().find(|(_, id)| base.join(id).join(format!("{id}.conf")).is_file()) else { return };
    let _ = std::fs::create_dir_all(&now);
    let copy = |from: &str, to: &str| {
        let Ok(text) = std::fs::read_to_string(base.join(id).join(from)) else { return };
        if now.join(to).exists() {
            return;
        }
        // (a key or a start line may call the program itself)
        let text = text.replace(&format!("# {name} settings"), "# Glyde settings").replace(&format!("{id} msg "), "glyde msg ");
        match std::fs::write(now.join(to), text) {
            Ok(()) => tracing::info!("{to} brought along from {name}"),
            Err(e) => tracing::warn!("{to}: {e}"),
        }
    };
    copy("autostart", "autostart");
    copy("hyprlock.conf", "hyprlock.conf");
    copy(&format!("{id}.conf"), "glyde.conf");
}

/// A session of an older name that ended badly left its colours on.
pub fn undress(base: &Path) {
    for (name, id) in NAMES {
        for file in ["gtk-4.0/gtk.css", "gtk-3.0/gtk.css", "gtk-3.0/settings.ini"] {
            let file = base.join(file);
            let Ok(text) = std::fs::read_to_string(&file) else { continue };
            let mut aside = file.as_os_str().to_owned();
            aside.push(format!(".before-{id}"));
            let theirs = ["/*", "#"].iter().any(|c| text.starts_with(&format!("{c} {name}, while its session runs")));
            if !theirs && !text.trim().is_empty() {
                continue;
            }
            if Path::new(&aside).exists() {
                let _ = std::fs::rename(aside, &file);
            } else if theirs {
                let _ = std::fs::remove_file(&file);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_along() {
        let base = std::env::temp_dir().join(format!("glyde-past-{}", std::process::id()));
        let (name, id) = NAMES[0];
        let old = base.join(id);
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(base.join("gtk-4.0")).unwrap();
        std::fs::create_dir_all(base.join("gtk-3.0")).unwrap();
        let picture = format!("image:/home/x/.local/share/{id}/wallpapers/a.jpg");
        std::fs::write(old.join(format!("{id}.conf")), format!("# {name} settings (x)\nwallpaper = {picture}\nbind = J {id} msg next\n")).unwrap();
        bring(&base);
        let now = || std::fs::read_to_string(base.join("glyde/glyde.conf")).unwrap();
        assert_eq!(now(), format!("# Glyde settings (x)\nwallpaper = {picture}\nbind = J glyde msg next\n"));
        // the old stays, and what was changed since is not overwritten
        assert!(old.join(format!("{id}.conf")).exists());
        std::fs::write(base.join("glyde/glyde.conf"), "accent = red\n").unwrap();
        bring(&base);
        assert_eq!(now(), "accent = red\n");
        // colours left on: the user's own comes back, a file that is only ours goes, others stay
        std::fs::write(base.join("gtk-4.0/gtk.css"), format!("/* {name}, while its session runs: */\n")).unwrap();
        std::fs::write(base.join(format!("gtk-4.0/gtk.css.before-{id}")), "/* mine */").unwrap();
        std::fs::write(base.join("gtk-3.0/settings.ini"), format!("# {name}, while its session runs\n")).unwrap();
        std::fs::write(base.join("gtk-3.0/gtk.css"), "/* other */").unwrap();
        undress(&base);
        assert_eq!(std::fs::read_to_string(base.join("gtk-4.0/gtk.css")).unwrap(), "/* mine */");
        assert!(!base.join("gtk-3.0/settings.ini").exists());
        assert_eq!(std::fs::read_to_string(base.join("gtk-3.0/gtk.css")).unwrap(), "/* other */");
        let _ = std::fs::remove_dir_all(&base);
    }
}
