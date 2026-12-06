#!/bin/bash
# Development: (re)start Glyde nested in Hyprland on workspace 2, with Calculator and htop.
#   tools/dev-nested.sh [--bus]   --bus: on a private D-Bus (to test notifications)
cd "$(dirname "$0")/../compositor"
N=./target/release/glyde
# never the real session's socket: "quit" below would end it
export GLYDE_SOCKET=${XDG_RUNTIME_DIR:-/tmp}/glyde-nested.sock
LOG=${XDG_RUNTIME_DIR:-/tmp}/glyde-dev.log
$N msg quit >/dev/null 2>&1; sleep 1
if [ "${1:-}" = --bus ]; then setsid nohup dbus-run-session -- $N > "$LOG" 2>&1 &
else setsid nohup $N > "$LOG" 2>&1 & fi
sleep 2
command -v hyprctl >/dev/null && [ -n "$HYPRLAND_INSTANCE_SIGNATURE" ] && A=$(hyprctl clients -j | python3 -c 'import json,sys; c=[w for w in json.load(sys.stdin) if w["title"]=="Smithay" or "glyde" in w["class"].lower()]; print(c[-1]["address"] if c else "")')
[ -n "$A" ] && hyprctl dispatch "hl.dsp.window.move({workspace=\"2\", window=\"address:$A\", follow=false})" >/dev/null
sleep 1
$N msg spawn gnome-calculator >/dev/null; sleep 1.5
$N msg spawn 'foot -e htop' >/dev/null; sleep 1.5
$N msg status
