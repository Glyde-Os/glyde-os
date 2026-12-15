//! "Report a problem" (Settings > About): GitHub's form for a new issue in the browser, with what
//! helps to find the fault filled in. Nothing is sent from here; no names, addresses or serial
//! numbers are put in it.

use std::path::Path;

use crate::Desk;

const NEW: &str = "https://github.com/Glyde-Os/glyde-os/issues/new";

fn read(p: &str) -> String {
    std::fs::read_to_string(p).unwrap_or_default().trim().to_string()
}

/// The first line `key<sep>value` of a file like /proc/cpuinfo.
fn field(text: &str, key: &str, sep: char) -> Option<String> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once(sep)?;
        (k.trim() == key).then(|| v.trim().trim_matches('"').to_string())
    })
}

/// The graphics cards' drivers: "i915", "amdgpu, nvidia".
fn graphics() -> String {
    let mut out: Vec<String> = std::fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().strip_prefix("card").is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())))
        .filter_map(|e| {
            let u = std::fs::read_to_string(e.path().join("device/uevent")).ok()?;
            let id = field(&u, "PCI_ID", '=').map(|i| format!(" ({i})")).unwrap_or_default();
            Some(format!("{}{id}", field(&u, "DRIVER", '=')?))
        })
        .collect();
    out.sort();
    out.dedup();
    if out.is_empty() { "?".into() } else { out.join(", ") }
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn body(screen: &str) -> String {
    let mem = field(&read("/proc/meminfo"), "MemTotal", ':').and_then(|m| m.split_whitespace().next()?.parse::<f64>().ok());
    let model = format!("{} {}", read("/sys/class/dmi/id/sys_vendor"), read("/sys/class/dmi/id/product_name"));
    let about = [
        ("Glyde", env!("CARGO_PKG_VERSION").to_string()),
        ("Running", if Path::new("/run/archiso").exists() { "live, from the USB stick" } else { "installed" }.into()),
        ("System", format!("{}, Linux {}", field(&read("/etc/os-release"), "PRETTY_NAME", '=').unwrap_or("?".into()), read("/proc/sys/kernel/osrelease"))),
        ("PC", model.trim().to_string()),
        ("Processor", field(&read("/proc/cpuinfo"), "model name", ':').unwrap_or("?".into())),
        ("Memory", mem.map(|k| format!("{:.0} GB", k / 1048576.0)).unwrap_or("?".into())),
        ("Graphics", graphics()),
        ("Screen", screen.to_string()),
    ];
    let mut s = String::from("**What happened?**\n\n\n**What did you expect?**\n\n\n**How can we make it happen again?**\n1. \n\n---\n");
    for (k, v) in about {
        s += &format!("- {k}: {v}\n");
    }
    s
}

impl Desk {
    pub fn report_problem(&mut self) {
        let (w, h, scale) = (self.pixels.w, self.pixels.h, self.config.scale.clone());
        let url = format!("{NEW}?body={}", encode(&body(&format!("{w} x {h}, size {scale}"))));
        self.close_settings();
        self.spawn_shell(&format!("xdg-open '{url}'"));
        self.say("The report opens in your browser: nothing is sent until you press Create there");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form() {
        assert_eq!(encode("a b&c='\n"), "a%20b%26c%3D%27%0A");
        assert_eq!(field("PRETTY_NAME=\"Glyde OS\"\nX=1", "PRETTY_NAME", '=').as_deref(), Some("Glyde OS"));
        let b = body("1920 x 1080");
        assert!(b.contains(&format!("- Glyde: {}", env!("CARGO_PKG_VERSION"))) && b.contains("1920 x 1080"));
        // (GitHub takes addresses up to about 8000 letters)
        assert!(NEW.len() + encode(&b).len() < 4000);
        // the user's own name isn't in it
        if let Some(u) = std::env::var("USER").ok().filter(|u| u.len() > 3) {
            assert!(!b.contains(&u));
        }
        println!("{b}");
    }
}
