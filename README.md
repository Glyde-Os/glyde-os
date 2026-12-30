<p align="center"><img src="look/logo/glyde-banner-wide.jpg" alt="Glyde OS: the night drive desktop. Arch-based Linux, cockpit desktop"></p>

[![check](https://github.com/Glyde-Os/glyde-os/actions/workflows/check.yml/badge.svg)](https://github.com/Glyde-Os/glyde-os/actions/workflows/check.yml)

# Glyde OS

A light Linux desktop built like the cockpit of a car driving at night.

Glyde has its own compositor, **Glyde Desktop** (Rust, [Smithay](https://github.com/Smithay/smithay)): no top bar, no
window juggling. The app you use fills the windshield; one dash along the bottom holds everything else.

- **Gears by name** — `1 Browser  2 Files  +`: click one to shift. Hover for a live mirror, hold Super for every gear.
- **The drive line** (Super+Space) — one field for apps, files, quick math, settings, Wi-Fi and Bluetooth.
- **The Living Road** — a live wallpaper: a night drive with a neon city, lamps, palms and weather, that follows your
  music and your messages. Moves only when it's seen; everything has an off switch.
- **Its own apps** — Files, Notes, Pictures, Music, Store and **Glyde Browser** (Glyde's own build of Firefox: uBlock Origin built in, no data collection, and Glyde's look, trip log, mirrors and AXEL),
  in Glyde's look.
- **AXEL, if you want him** — an optional assistant in the drive line or out loud (Super+A) that can also drive the
  desktop ("open the browser", "timer 5 tea"). Off until you choose an AI: your own Claude, Gemini or ChatGPT
  account, or a local model. Glyde works fully without one. His voice and hearing run on your own machine.
- **The rest you need** — several screens, touch, screen lock, battery warnings, system updates, a safe-mode boot entry.

Website: **https://glyde-os.github.io** · Video: **[what Glyde can do, 6 minutes on YouTube](https://www.youtube.com/watch?v=U_NiXVZbmic)**

> **Status: early (0.1).** Used daily, installed fresh on real laptops and tested in virtual machines. Expect rough edges, and please
> report what you find in [Issues](../../issues). Questions, ideas and screenshots are welcome in [Discussions](../../discussions).

**Newest update: 0.1.23** (28 December 2026): Glyde Browser is now Glyde's own build of Firefox: faster, works on every site, uBlock Origin built in, Glyde's look, trip log, mirrors and AXEL. Already have Glyde? Get it from **Settings > Update**. Since then, a Glyde Browser update: the passenger seat (two pages side by side) is in its menu and has a button in the top bar. [Every change](CHANGELOG.md).

## What it needs

- A 64-bit PC with graphics that do OpenGL ES 2 or newer: Intel and AMD; NVIDIA GTX 16xx, RTX and newer get NVIDIA's
  driver, older NVIDIA cards the open nouveau driver (not tested on real NVIDIA hardware yet).
- 4 GB of memory, about 20 GB of disk, the internet while installing.
- AXEL thinks with the AI you choose in Settings > AXEL: **[Claude Code](https://claude.com/claude-code)**, Gemini
  CLI, ChatGPT (Codex) with your own account, or a free local model through Ollama. Without one Glyde works fully and
  AXEL tells you what he needs; the drive line still finds apps and files and does math. His voice (about 300 MB) is
  downloaded at the first login; `tools/voice-setup.sh --kokoro` does it by hand.

## Install

**On an existing Arch Linux**

```sh
git clone https://github.com/Glyde-Os/glyde-os && cd glyde-os
cd packaging/glyde && makepkg -si      # builds Glyde Desktop and its apps
```

Then choose **Glyde** on your login screen. `pkexec tools/install.sh` / `--remove` is the quick way while developing.

What's new in each update: [CHANGELOG.md](CHANGELOG.md).

**As a whole system** — download the ISO from [Releases](../../releases), write it to a USB stick (Fedora Media
Writer, Ventoy, `dd`), start the PC from it and press *Install Glyde OS*. It installs beside Windows or on a whole disk.
To build the ISO yourself: `sudo iso/build.sh`.

## Build and test

```sh
cd compositor
cargo build --release          # target/release/glyde
cargo test --release
target/release/glyde bench road.ppm hour=22 cabin=0   # render and time the Living Road off-screen
```

Running `glyde` inside another Wayland desktop opens it in a window, for trying things safely.
`glyde msg <command>` talks to a running Glyde (`glyde msg status`, `glyde msg dashboard off`, …).

## Security and privacy

No telemetry, no accounts of its own; signed updates; the AI only if you choose one. What Glyde
sends where, what protects you, and how to report a problem privately: [SECURITY.md](SECURITY.md).
Which parts are Glyde's own code and which proven programs do the sensitive work (passwords, the lock, updates):
[How Glyde is built](HOW-IT-IS-BUILT.md).

## Licence

Glyde OS is free software under the **GNU General Public License v3.0 or later** — see [LICENSE](LICENSE).
Everything you see is drawn by Glyde's own code; what it uses and asks for is listed in [CREDITS.md](CREDITS.md).

Glyde OS is based on [Arch Linux](https://archlinux.org) and is not affiliated with or endorsed by Arch Linux,
Anthropic, Google, OpenAI or Mozilla; their names are used only to say what Glyde works with.
