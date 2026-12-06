#!/usr/bin/env bash
# Film AXEL for the intro video, in an account where Claude Code is logged in: over the Living Road
# (apps out of sight), he is asked two things and answers aloud. Screen and sound are recorded.
# The account's own wallpaper and accent are put back afterwards, whatever happens.
#   OUT (default /var/tmp/glyde-film): axel.mkv, axel-marks.txt
set -u
OUT=${OUT:-/var/tmp/glyde-film}
mkdir -p "$OUT"
CONF=~/.config/glyde/glyde.conf
WALL=$(sed -n 's/^wallpaper = //p' "$CONF"); ACCENT=$(sed -n 's/^accent = //p' "$CONF")
g() { glyde msg "$@" >/dev/null; }
w() { sleep "$1"; }
M="$OUT/axel-marks.txt"; : > "$M"
mark() { echo "$(( ($(date +%s%N) - T0) / 1000000 )) $*" >> "$M"; }
typ() { local s=$1 i; for ((i = 0; i < ${#s}; i++)); do g key "${s:i:1}"; sleep 0.09; done; }
REC=
put_back() {
    [ -n "$REC" ] && kill -INT "$REC" 2>/dev/null && wait "$REC"
    g home
    [ -n "$WALL" ] && g wallpaper "${WALL#image:}"
    [ -n "$ACCENT" ] && g do "accent $ACCENT"
    g road hour -1
}
trap put_back EXIT

# a question AXEL hasn't seen in this conversation: start him fresh, wait while his voice loads
g do "accent amber"; g do "wallpaper drive"; g road hour 22.5; g home; w 3
"$HOME/.local/share/glyde/voice/kokoro/venv/bin/python" -I "$HOME/.local/share/glyde/voice/kokoro/axel-say.py" --warm 2>/dev/null
w 8
SINK="$(pactl get-default-sink).monitor"
wf-recorder -y -f "$OUT/axel.mkv" -c libx264 -p crf=16 -p preset=veryfast --audio="$SINK" >"$OUT/axel-rec.log" 2>&1 &
REC=$!
w 2; T0=$(date +%s%N)

ask() {  # typed where it can be seen, then asked
    g launcher; w 0.8; typ "$1"; w 1; g escape; g ask "$1"
}
mark q1;   ask "Good evening AXEL. Who are you?"; w 22
mark q2;   ask "Set a timer for ten minutes: the pizza."; w 16
mark end
