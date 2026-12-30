# Credits

Nothing in this repository is taken from a film, a series, a game or another desktop. The road, the car, the dials, the
icons and the arrow are drawn by this program's own code (`road.glsl`, `cabin.glsl`, `shapes.rs`, `wallpaper.rs`).
No sounds or models are shipped, and no fonts except the period themes' (below). The live USB's boot menu
shows Glyde's own logo (`iso/syslinux-splash.png`), not Arch's: Arch Linux's name and logo are Arch's trademarks, and
Glyde OS is based on Arch Linux, not part of it or endorsed by it.

## Wallpapers (look/wallpapers, installed in /usr/share/backgrounds/glyde)
- Eight are pictures of the road, drawn by Glyde itself: part of Glyde OS.
- Eleven are photographs of Finnish nature and the northern lights from Wikimedia Commons, under CC0, CC BY 2.0/4.0
  and CC BY-SA 2.0/4.0, resized and cropped to 3840×2160. Each photographer, licence and source page is in
  `look/wallpapers/CREDITS.txt`, which is installed beside them.

## Period themes (1900, 1910, 1920)
- The photos (look/eras/photos, installed in /usr/share/glyde/era) were made for Glyde OS with Google's Gemini
  image model and are part of Glyde OS. No real photograph or photographer is shown.
- The roads, dashes and dials of each period are drawn by Glyde itself (`look/eras/make.py`, `era.rs`).
- The period letters are built into Glyde, each under the SIL Open Font License (its licence is beside it in
  look/eras/fonts): Elsie and Elsie Swash Caps (1900), Goudy Bookletter 1911 and Federo (1910), Josefin Sans
  and Limelight (1920).

## Used when installed on the computer
- Orbitron (SIL Open Font License), for numbers and labels; the system's sans-serif for everything else
- hyprlock or swaylock, the screen lock
- NetworkManager, BlueZ, PipeWire (`wpctl`), pacman and checkupdates, through their own interfaces
- Glyde Browser: Glyde's own build of Mozilla Firefox (MPL 2.0), with uBlock Origin (GPLv3) built in; GStreamer for video in Glyde's own apps
- AXEL's mind, chosen by the user, none of them included: Claude Code (Anthropic), Gemini CLI (Google), Codex
  (OpenAI) with the user's own account, or a local model through Ollama
- Flatpak and Flathub, for the Glyde Store

## Asked over the network
- open-meteo.com, for the weather on the road: only when the user names a place
- glyde-os.github.io/repo, for Glyde's updates (Settings > Update)
- Glyde Browser: the search engine the user picks (DuckDuckGo by default), and the ad and cookie-banner filter lists
  it downloads and keeps up to date: EasyList and Fanboy's lists (easylist.to, CC BY-SA 3.0 / GPL-3.0), uBlock Origin's
  uAssets lists (GPL-3.0), the Finnish EasyList addition. They are fetched to the user's machine, not shipped here.

## Libraries
Smithay (MIT), zbus, calloop, fontdue, image, tracing, serde and what they need. All of them are under MIT, Apache-2.0,
BSD, ISC, Zlib, Unlicense, 0BSD or Unicode-3.0 terms (checked with `cargo metadata`, 2026-11-25); r-efi also offers LGPL,
its MIT choice is used.

## AXEL's voice (downloaded by tools/voice-setup.sh to the user's machine at first login, not in this repo or the ISO)
- Kokoro (hexgrad/Kokoro-82M, Apache-2.0) through kokoro-onnx (thewh1teagle, MIT) and its voices file: AXEL's voice.
- piper (rhasspy/piper, MIT): speech, run on the machine.
- Voice "alan" (en_GB, medium) from rhasspy/piper-voices; recordings from MycroftAI mimic3-voices (apope),
  fine-tuned from the lessac voice: the fallback when Kokoro can't run. It's downloaded, never shipped; check its
  licence before ever putting it in an ISO.
- whisper.cpp (MIT) and OpenAI's Whisper base model (MIT): listening, run on the machine.
