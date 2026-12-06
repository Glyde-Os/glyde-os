//! Each app's own icon, for its tab on the dash. Found as the desktop does it: the app's
//! .desktop file (by app id, StartupWMClass or program), its Icon=, then the icon theme
//! (Glyde → Papirus-Dark → hicolor ...). SVGs are drawn once by rsvg-convert and kept in
//! ~/.cache/glyde/icons; all of that happens in a thread, so the dash never waits.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{element::texture::TextureBuffer, gles::GlesTexture, ImportMem},
    },
    reexports::calloop::channel::{self, Event, Sender},
    utils::{Size, Transform},
};

use crate::Desk;

/// Drawn at this many pixels, shown at half that (the dash's 18): sharp on a HiDPI screen too
pub const PX: u32 = 36;

type Found = (String, Option<(Vec<u8>, (i32, i32))>);

pub struct Icons {
    /// by app id: the texture, or None when the app has no icon to be found
    pub textures: HashMap<String, Option<TextureBuffer<GlesTexture>>>,
    /// found, waiting to be uploaded
    waiting: Vec<Found>,
    tx: Sender<Found>,
}

pub fn init(event_loop: &smithay::reexports::calloop::LoopHandle<'static, Desk>) -> Icons {
    let (tx, rx) = channel::channel();
    event_loop
        .insert_source(rx, |event, _, state: &mut Desk| {
            if let Event::Msg(found) = event {
                state.icons.waiting.push(found);
                state.needs_redraw = true;
            }
        })
        .expect("icons channel");
    Icons { textures: HashMap::new(), waiting: Vec::new(), tx }
}

impl Icons {
    /// The icon of `app` (its app id), if it's ready; asked for the first time, it is looked for.
    pub fn want(&mut self, app: &str) -> bool {
        if app.is_empty() {
            return false;
        }
        match self.textures.get(app) {
            Some(t) => t.is_some(),
            None => {
                // (None until found: asked once only)
                self.textures.insert(app.to_string(), None);
                let (tx, app) = (self.tx.clone(), app.to_string());
                std::thread::spawn(move || {
                    let px = find(&app).and_then(|p| raster(&p));
                    let _ = tx.send((app, px));
                });
                false
            }
        }
    }

    pub fn get(&self, app: &str) -> Option<&TextureBuffer<GlesTexture>> {
        self.textures.get(app).and_then(|t| t.as_ref())
    }
}

impl Desk {
    /// Found icons onto the graphics chip (needs the renderer, so it happens while drawing).
    pub fn upload_icons(&mut self) {
        if self.icons.waiting.is_empty() {
            return;
        }
        let found = std::mem::take(&mut self.icons.waiting);
        let Some(backend) = self.backend.as_mut() else { return };
        let renderer = backend.renderer();
        for (app, px) in found {
            let Some((px, (w, h))) = px else { continue };
            if let Ok(tex) = renderer.import_memory(&px, Fourcc::Abgr8888, Size::from((w, h)), false) {
                self.icons.textures.insert(app, Some(TextureBuffer::from_texture(renderer, tex, 2, Transform::Normal, None)));
            }
        }
    }
}

fn data_dirs() -> Vec<PathBuf> {
    let home = crate::state::home();
    let mut dirs = vec![std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"))];
    let sys = std::env::var("XDG_DATA_DIRS").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(sys.split(':').map(PathBuf::from));
    for d in ["/usr/local/share", "/usr/share", "/var/lib/flatpak/exports/share"] {
        let d = PathBuf::from(d);
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    dirs.push(home.join(".local/share/flatpak/exports/share"));
    dirs
}

/// The .desktop files that may be the app's, best first: named after its app id, then with
/// that StartupWMClass, then starting that program.
pub fn desktop_files(app: &str) -> Vec<String> {
    let lower = app.to_lowercase();
    let last = lower.rsplit('.').next().unwrap_or(&lower).to_string();
    let mut named = Vec::new();
    let mut by_class = None;
    let mut by_exec = None;
    for d in data_dirs() {
        let apps = d.join("applications");
        // the usual case: the file is named after the app id
        for f in [format!("{app}.desktop"), format!("{lower}.desktop")] {
            if let Ok(s) = std::fs::read_to_string(apps.join(&f)) {
                named.push(s);
            }
        }
        if !named.is_empty() {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&apps) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "desktop") {
                continue;
            }
            let Ok(s) = std::fs::read_to_string(&p) else { continue };
            if by_class.is_none() && entry(&s, "StartupWMClass").is_some_and(|c| c.to_lowercase() == lower) {
                by_class = Some(s);
                continue;
            }
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            let exec = entry(&s, "Exec")
                .and_then(|e| e.split_whitespace().find(|w| !w.contains('=')).map(|w| w.rsplit('/').next().unwrap_or(w).to_lowercase()));
            if by_exec.is_none() && (exec.as_deref() == Some(last.as_str()) || stem.rsplit('.').next() == Some(last.as_str())) {
                by_exec = Some(s);
            }
        }
    }
    named.into_iter().chain(by_class).chain(by_exec).collect()
}

/// How to start the app again (its .desktop file's Exec, without the %-codes); or its own name.
pub fn start_command(app: &str) -> Option<String> {
    let exec = desktop_files(app).iter().find_map(|s| entry(s, "Exec")).map(|e| {
        e.split_whitespace().filter(|w| !(w.len() == 2 && w.starts_with('%'))).collect::<Vec<_>>().join(" ").replace("%%", "%")
    });
    exec.or_else(|| {
        let last = app.rsplit('.').next().unwrap_or(app).to_lowercase();
        let on_path = std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(&last).is_file()));
        on_path.then_some(last)
    })
}

/// The .desktop file's Icon= for an app id; or the id itself as an icon name.
fn icon_name(app: &str) -> Vec<String> {
    let lower = app.to_lowercase();
    let last = lower.rsplit('.').next().unwrap_or(&lower).to_string();
    let mut names: Vec<String> = desktop_files(app).iter().filter_map(|s| entry(s, "Icon")).collect();
    names.push(app.to_string());
    names.push(lower.clone());
    names.push(last);
    names.dedup();
    names
}

/// A key's value in the [Desktop Entry] part of a .desktop file.
fn entry(text: &str, key: &str) -> Option<String> {
    let mut main = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            main = line == "[Desktop Entry]";
            continue;
        }
        if main {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == key {
                    let v = v.trim();
                    return (!v.is_empty()).then(|| v.to_string());
                }
            }
        }
    }
    None
}

/// The icon theme in use and the ones it falls back on.
fn themes() -> Vec<String> {
    let mut t = Vec::new();
    if let Ok(out) = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "icon-theme"]).output() {
        let name = String::from_utf8_lossy(&out.stdout).trim().trim_matches('\'').to_string();
        if !name.is_empty() {
            t.push(name);
        }
    }
    for n in ["Glyde", "Papirus-Dark", "Papirus", "breeze-dark", "Adwaita", "hicolor"] {
        if !t.iter().any(|x| x == n) {
            t.push(n.into());
        }
    }
    t
}

const SIZES: &[&str] = &["48x48", "64x64", "scalable", "96x96", "128x128", "256x256", "512x512", "32x32", "symbolic"];

/// The file of the app's icon.
fn find(app: &str) -> Option<PathBuf> {
    let names = icon_name(app);
    // a path, as some .desktop files give
    if let Some(p) = names.iter().map(PathBuf::from).find(|p| p.is_absolute() && p.is_file()) {
        return Some(p);
    }
    let dirs: Vec<PathBuf> = std::iter::once(crate::state::home().join(".icons")).chain(data_dirs().into_iter().map(|d| d.join("icons"))).collect();
    let themes = themes();
    for name in &names {
        for theme in &themes {
            for d in &dirs {
                let t = d.join(theme);
                if !t.is_dir() {
                    continue;
                }
                for size in SIZES {
                    for sub in [format!("{size}/apps"), format!("apps/{}", size.split('x').next().unwrap_or(size))] {
                        for ext in ["svg", "png"] {
                            let p = t.join(&sub).join(format!("{name}.{ext}"));
                            if p.is_file() {
                                return Some(p);
                            }
                        }
                    }
                }
            }
        }
        for ext in ["svg", "png", "xpm"] {
            let p = PathBuf::from(format!("/usr/share/pixmaps/{name}.{ext}"));
            if p.is_file() && ext != "xpm" {
                return Some(p);
            }
        }
    }
    None
}

/// The icon as RGBA pixels, PX square; SVGs drawn by rsvg-convert, and kept.
fn raster(path: &Path) -> Option<(Vec<u8>, (i32, i32))> {
    use std::hash::{Hash, Hasher};
    let svg = path.extension().is_some_and(|x| x == "svg");
    let img = if svg {
        let time = path.metadata().and_then(|m| m.modified()).ok();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (path, time, PX).hash(&mut h);
        let dir = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).unwrap_or_else(|| crate::state::home().join(".cache")).join("glyde/icons");
        let kept = dir.join(format!("{:016x}.png", h.finish()));
        if !kept.is_file() {
            let _ = std::fs::create_dir_all(&dir);
            let part = kept.with_extension("part.png");
            let ok = std::process::Command::new("rsvg-convert")
                .args(["-w", &PX.to_string(), "-h", &PX.to_string(), "-a", "-o"])
                .arg(&part)
                .arg(path)
                .status()
                .is_ok_and(|s| s.success());
            if !ok {
                tracing::info!("icon {}: rsvg-convert couldn't draw it", path.display());
                return None;
            }
            std::fs::rename(&part, &kept).ok()?;
        }
        image::open(&kept).ok()?
    } else {
        image::open(path).ok()?
    };
    let img = img.resize(PX, PX, image::imageops::FilterType::Triangle).to_rgba8();
    let (w, h) = (img.width() as i32, img.height() as i32);
    // the texture takes premultiplied colour
    let mut px = img.into_raw();
    for p in px.chunks_exact_mut(4) {
        let a = p[3] as u16;
        for c in &mut p[..3] {
            *c = ((*c as u16 * a + 127) / 255) as u8;
        }
    }
    Some((px, (w, h)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_desktop_entry_only() {
        let s = "[Desktop Entry]\nName=X\nIcon=firefox\n\n[Desktop Action new]\nIcon=other\n";
        assert_eq!(entry(s, "Icon").as_deref(), Some("firefox"));
        assert_eq!(entry("[Desktop Action a]\nIcon=x\n", "Icon"), None);
    }
}
