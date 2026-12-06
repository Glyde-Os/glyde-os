#!/usr/bin/env bash
# Film Glyde for the intro video: runs inside a Glyde session (from ~/.config/glyde/autostart),
# plays the scenes at an unhurried pace and records the screen with wf-recorder.
#   OUT (default /var/tmp/glyde-film): raw.mkv, and marks.txt ("milliseconds scene") for the captions.
#   SEED (default $OUT/seed): Pictures/ and Documents/ copied into the account first, so no scene is empty.
# Ends with the screen locked; it unlocks with the account's password.
set -u
OUT=${OUT:-/var/tmp/glyde-film}
SEED=${SEED:-$OUT/seed}
mkdir -p "$OUT"
# only once: the next login is an ordinary one
sed -i "/film-demo/d" ~/.config/glyde/autostart 2>/dev/null
[ -d "$SEED" ] && cp -rn "$SEED"/. ~/
M="$OUT/marks.txt"; : > "$M"
g() { glyde msg "$@" >/dev/null; }
w() { sleep "$1"; }
mark() { echo "$(( ($(date +%s%N) - T0) / 1000000 )) $*" >> "$M"; }
# type into the drive line like a person
typ() { local s=$1 i; for ((i = 0; i < ${#s}; i++)); do g key "${s:i:1}"; sleep 0.14; done; }
pick() { g launcher; w 0.8; typ "$1"; w 1.6; g launch; }

w 6                                   # the session settles
g do "accent amber"; g do "wallpaper drive"; g road hour 22.5; w 1
wf-recorder -y -f "$OUT/raw.mkv" -c libx264 -p crf=16 -p preset=veryfast >"$OUT/rec.log" 2>&1 &
REC=$!
w 2; T0=$(date +%s%N)

mark ignition;   g ignition; w 11
mark road;       w 5
mark dusk;       g road hour 19.6; w 5
mark rain;       g road rain 1; w 6; g road rain 0
mark day;        g road hour 13; w 5; g road hour 22.5; w 2
mark dash;       g home; w 7
mark driveline;  g launcher; w 1; typ "42*19"; w 2.5; g escape; w 1
                 pick "files"; w 4
mark pictures;   g spawn "glyde-pictures \"$HOME/Pictures/Neon city.jpg\""; w 6
mark notes;      g spawn "glyde-notes \"$HOME/Documents/hello.py\""; w 5
mark passenger;  g do "pair pictures | notes"; w 6; g do "passenger"; w 2
mark gears;      g gear 1; w 2; g gear 2; w 2; g gear 3; w 2
mark switcher;   g switch next; w 1.5; g switch next; w 1.5; g switch commit; w 3
mark accent;     for a in cyan violet green amber; do g do "accent $a"; w 2.5; done
mark lake;       g home; w 1; g do "wallpaper horizon"; w 6; g do "wallpaper drive"; w 3; g home; w 1
mark settings;   g settings 0; w 4; g skey down; w 3; g skey esc; w 2
mark lock;       g do "lock"; w 5
mark end
kill -INT $REC; wait $REC
echo done >> "$M"
