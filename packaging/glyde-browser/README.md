# Glyde Browser

Glyde's own build of Firefox: Glyde's name, logo and look (it follows the Glyde theme you pick),
uBlock Origin built in, Mozilla's data collection off, and Glyde's own features in a built-in add-on.

- `PKGBUILD` builds it from Mozilla's source, on top of Arch's Firefox recipe (PGO + LTO, about 1.5 h).
  `makepkg -R` repacks in minutes when only Glyde's own files changed.
- `branding/` the name and links; `glyde.cfg` the settings (privacy picks adapted from LibreWolf, MPL 2.0),
  plus the code that dresses the browser, installs the add-on and adds Glyde's shortcuts;
  `policies.json` the rules (no telemetry, studies or Mozilla account; uBlock Origin; DuckDuckGo).
- `look/` the Glyde look (`glyde-theme.css`) and AXEL's helper (`axel-host`, native messaging host `os.glyde.axel`).
- `addon/` the Glyde add-on (part of the app, so it needs no outside signature): trip log (Ctrl+H),
  mirrors (Ctrl+Shift+A) and AXEL (Ctrl+J). The passenger seat (Ctrl+Alt+P) is Firefox's split view.
