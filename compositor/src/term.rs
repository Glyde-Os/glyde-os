//! The terminal in Glyde's clothes: foot in the dash's dark glass and colours, the cursor and
//! the selection in the accent, and the PC's facts (fastfetch, Glyde's road on the left) on top
//! of a terminal Glyde opens. Only when the user has no foot.ini of their own: theirs wins.
//! The files are written fresh each time (the accent may have changed) under $XDG_RUNTIME_DIR.

use std::path::PathBuf;

fn dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("glyde")
}

fn hex([r, g, b]: [f32; 3]) -> String {
    let c = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("{:02x}{:02x}{:02x}", c(r), c(g), c(b))
}

fn toward(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

const BACK: [f32; 3] = [0.059, 0.059, 0.071];

fn foot_ini() -> String {
    let a = crate::cockpit::accent_rgb();
    let ini = format!(
        "# Glyde's terminal look, written by Glyde. Your own ~/.config/foot/foot.ini replaces it.
font=monospace:size=12
pad=16x14
initial-color-theme=dark

[cursor]
style=beam
blink=yes

[colors-dark]
background=0f0f12
foreground=e8e4e0
cursor=0f0f12 {acc}
selection-background={sel}
selection-foreground=f4f1ee
urls={acc}
regular0=1c1c22
regular1=ff5a4f
regular2=4fd68a
regular3=ffb347
regular4=5aa9ff
regular5=c08cff
regular6=3fd6e0
regular7=c9c4bf
bright0=5a5752
bright1=ff7a70
bright2=7ae8a6
bright3=ffc970
bright4=85c0ff
bright5=d4adff
bright6=74e6ee
bright7=f4f1ee
scrollback-indicator=0f0f12 {acc}
search-box-match=0f0f12 {acc}
",
        acc = hex(a),
        sel = hex(toward(BACK, a, 0.38)),
    );
    if crate::era::on() { period(ini, a) } else { ini }
}

/// The same terminal in the period theme worn: its paper, and on light paper inks for colours.
fn period(ini: String, a: [f32; 3]) -> String {
    let l = crate::era::look();
    let (paper, ink) = (crate::era::rgb(l.glass), crate::era::rgb(l.text));
    let inks: &[(&str, &str)] = if l.light {
        &[
            ("regular0", "2c2418"), ("regular1", "a02a18"), ("regular2", "3f6420"), ("regular3", "8a5206"), ("regular4", "1d4a78"), ("regular5", "6a3a78"), ("regular6", "1c6460"), ("regular7", "5f4e35"),
            ("bright0", "7b6747"), ("bright1", "b8321f"), ("bright2", "4b7526"), ("bright3", "9c5a0a"), ("bright4", "265c94"), ("bright5", "7d478c"), ("bright6", "247873"), ("bright7", "1a150d"),
        ]
    } else {
        &[]
    };
    let line = |l: &str| -> String {
        let Some((key, _)) = l.split_once('=') else { return l.into() };
        let v = match key {
            "background" => hex(paper),
            "foreground" => hex(ink),
            "cursor" | "scrollback-indicator" | "search-box-match" => format!("{} {}", hex(paper), hex(a)),
            "selection-background" => hex(toward(paper, a, 0.34)),
            "selection-foreground" => hex(ink),
            k => match inks.iter().find(|i| i.0 == k) {
                Some(i) => i.1.into(),
                None => return l.into(),
            },
        };
        format!("{key}={v}")
    };
    ini.lines().map(line).collect::<Vec<_>>().join("\n") + "\n"
}

/// Glyde's logo (look/logo): the road into the accent's sun, and the word
const LOGO_SVG: &str = include_str!("../../look/logo/glyde-logo.svg");

/// The picture's width: 21 columns of foot's text (12 pt: about 10 pixels a column, 23 a line).
/// fastfetch would scale a picture by its own idea of a column, which isn't foot's, so the
/// picture is made as sixel here, at its size, and fastfetch only prints it ("raw").
const LOGO_PX: u32 = 210;
const LOGO_COLS: u32 = 22;
const LOGO_ROWS: u32 = 12;

/// The logo as sixel in the accent (kept: drawn again only for another accent).
fn logo_sixel() -> Option<PathBuf> {
    let a = hex(crate::cockpit::accent_rgb());
    let d = dir();
    let six = d.join(format!("logo3-{a}{}.sixel", if crate::era::on() { "-theme" } else { "" }));
    if six.is_file() {
        return Some(six);
    }
    let png = d.join("logo.png");
    let svg = d.join("logo.svg");
    let drawn = LOGO_SVG.replace("ACCENT", &format!("#{a}"));
    std::fs::write(&svg, if crate::era::on() { crate::era::recolour(&drawn) } else { drawn }).ok()?;
    let paper = format!("#{:06x}", crate::era::look().glass);
    let ok = std::process::Command::new("rsvg-convert").args(["-w", &LOGO_PX.to_string(), "--background-color", &paper, "-o"]).arg(&png).arg(&svg).status().is_ok_and(|s| s.success());
    // (a sixel is strips of six rows: a last one half used would be black below)
    let full = format!("{LOGO_PX}x{}", image::image_dimensions(&png).map_or(LOGO_PX, |d| d.1).div_ceil(6) * 6);
    let ok = ok && std::process::Command::new("magick").arg(&png).args(["-background", &paper, "-gravity", "north", "-extent", &full]).arg("+dither").arg(format!("sixel:{}", six.display())).status().is_ok_and(|s| s.success());
    ok.then_some(six)
}

fn fetch_json(logo: &str) -> String {
    let [r, g, b] = crate::cockpit::accent_rgb().map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8);
    let acc = format!("38;2;{r};{g};{b}");
    let key = |k: &str, t: &str| serde_json::json!({"type": t, "key": k});
    // (fastfetch would see the sh it runs in, before the shell takes over)
    let shell = std::env::var("SHELL").ok().and_then(|s| s.rsplit('/').next().map(str::to_string)).unwrap_or_else(|| "sh".into());
    serde_json::json!({
        // a real picture (foot shows sixel), as tall as the facts beside it
        "logo": {"type": "raw", "source": logo, "width": LOGO_COLS, "height": LOGO_ROWS, "padding": {"top": 1, "left": 2, "right": 4}},
        "display": {"separator": "   ", "color": {"keys": acc, "title": acc}, "key": {"width": 10}},
        "modules": [
            "break",
            {"type": "title", "format": "{user-name}@{host-name}"},
            {"type": "custom", "format": "\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}"},
            {"type": "custom", "key": "DESKTOP", "format": "Glyde OS  \u{00b7}  AXEL"},
            key("SYSTEM", "os"),
            key("KERNEL", "kernel"),
            key("MACHINE", "host"),
            key("UPTIME", "uptime"),
            key("PACKAGES", "packages"),
            {"type": "custom", "key": "SHELL", "format": shell},
            key("SCREEN", "display"),
            key("CPU", "cpu"),
            key("GPU", "gpu"),
            key("MEMORY", "memory"),
            key("DISK", "disk"),
            key("BATTERY", "battery"),
            key("NETWORK", "localip"),
            "break",
            {"type": "colors", "symbol": "circle"},
        ]
    })
    .to_string()
}

/// The foot.ini to dress foot in; None when the user has their own (or it can't be written).
pub fn foot_config() -> Option<PathBuf> {
    if crate::config::folder().join("foot/foot.ini").exists() {
        return None;
    }
    let d = dir();
    std::fs::create_dir_all(&d).ok()?;
    let p = d.join("foot.ini");
    std::fs::write(&p, foot_ini()).ok()?;
    Some(p)
}

/// What a new terminal shows first: the PC's facts, then the shell. None without fastfetch.
pub fn greeting() -> Option<String> {
    if !crate::state::which("fastfetch") || !crate::state::which("magick") || !crate::state::which("rsvg-convert") {
        return None;
    }
    let d = dir();
    std::fs::create_dir_all(&d).ok()?;
    let cfg = d.join("fetch.jsonc");
    let logo = logo_sixel()?;
    std::fs::write(&cfg, fetch_json(&logo.to_string_lossy())).ok()?;
    Some(format!("sh -c 'fastfetch -c {} 2>/dev/null; exec \"${{SHELL:-/bin/bash}}\"'", cfg.display()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn colours() {
        assert_eq!(super::hex([1.0, 0.0, 0.5]), "ff0080");
        assert!(serde_json::from_str::<serde_json::Value>(&super::fetch_json("/x")).is_ok());
    }
}
