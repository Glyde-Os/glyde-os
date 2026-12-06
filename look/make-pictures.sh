#!/usr/bin/env bash
# The pictures of the boot menu and the login screen, in one accent: Glyde's own road at night and the car's
# instruments, drawn by `glyde bench` on this machine's graphics chip (nothing borrowed).
# tools/install-look.sh runs it with the user's accent; nothing of it is in git.
#   look/make-pictures.sh OUTDIR [#rrggbb] [path/to/glyde]
# OUTDIR/sddm: road.mp4 (the road alone, 12 s, loops without a seam), background.jpg (its first picture),
#   road-day.mp4 and background-day.jpg: the same road at midday (the login screen shows it from 8 to 17),
# OUTDIR/grub: background.png (the road alone), the GLYDE title, the menu's card and its chosen line, sizes.txt
set -euo pipefail
OUT=$1
A=${2:-#ff2a1f}
G=${3:-$(dirname "$0")/../compositor/target/release/glyde}
[ -x "$G" ] || { echo "no glyde to draw the road with: build it first (cargo build --release)" >&2; exit 1; }
mkdir -p "$OUT/sddm" "$OUT/grub"
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT

# the accent, as numbers 0..1, for the instruments
read -r AR AG AB < <(printf '%d %d %d\n' "0x${A:1:2}" "0x${A:3:2}" "0x${A:5:2}" | awk '{printf "%.3f %.3f %.3f\n",$1/255,$2/255,$3/255}')
ROAD=(hour=21 ar=$AR ag=$AG ab=$AB)

# ---- the road, rolling at rest as on the desktop: 360 pictures, the first 60 fading in from after the last
"$G" bench - "${ROAD[@]}" cabin=0 frames=360 fade=60 \
  | ffmpeg -loglevel error -y -f image2pipe -c:v ppm -framerate 30 -i - \
      -c:v libx264 -preset slow -crf 22 -tune film -pix_fmt yuv420p -movflags +faststart "$OUT/sddm/road.mp4"
# its first picture, still
ffmpeg -loglevel error -y -i "$OUT/sddm/road.mp4" -frames:v 1 "$T/first.png"
magick "$T/first.png" -quality 92 "$OUT/sddm/background.jpg"
# ---- the same road by day (mid-afternoon: the sun low on the right, clear of the name)
"$G" bench - hour=15.5 ar=$AR ag=$AG ab=$AB cabin=0 frames=360 fade=60 \
  | ffmpeg -loglevel error -y -f image2pipe -c:v ppm -framerate 30 -i - \
      -c:v libx264 -preset slow -crf 22 -tune film -pix_fmt yuv420p -movflags +faststart "$OUT/sddm/road-day.mp4"
ffmpeg -loglevel error -y -i "$OUT/sddm/road-day.mp4" -frames:v 1 -q:v 3 "$OUT/sddm/background-day.jpg"

# ---- the boot menu: the road alone, the sky a little darker
magick "$T/first.png" \( -size 1920x1080 gradient:'#7f7f7f'-'#ffffff' -crop 1920x540+0+0 -resize 1920x540! \
    -size 1920x540 xc:white -append \) -compose multiply -composite -depth 8 PNG24:"$OUT/grub/background.png"

# Glyde's colours (compositor/src/cockpit.rs)
GLASS='#0f0f12'; GLASS2='#15151a'; LINE='#23232a'; TEXT='#e8e4e0'; DIM='#a7a09a'; FAINT='#79736e'
mixc() {  # mixc #rrggbb #rrggbb K -> the first, K of the way to the second
  printf '#%02x%02x%02x' $(for i in 1 3 5; do awk "BEGIN{print int(0x${1:$i:2}*(1-$3)+0x${2:$i:2}*$3+0.5)}"; done)
}
UI=$(fc-match -f '%{file}' 'Noto Sans')
BRAND=$(fc-list : file family style | awk -F: '/Orbitron/ && /Medium/ && /\/usr\/share\// && !f {print $1; f=1}')
[ -n "$BRAND" ] || BRAND=$(fc-match -f '%{file}' Orbitron)
# PNGs as GRUB reads them: plain 8-bit RGBA, no extra chunks
piece() { magick "$1" -crop "$2" +repage -strip -depth 8 -define png:color-type=6 "PNG32:$3"; }  # FROM WxH+X+Y TO
save() { magick "$1" -strip -depth 8 -define png:color-type=6 "PNG32:$2"; }

# the name, as on the login screen: Orbitron 46, wide apart
magick -background none -fill "$TEXT" -font "$BRAND" -pointsize 46 -kerning 22 label:GLYDE -trim +repage "$T/title.png"
save "$T/title.png" "$OUT/grub/title.png"
TITLEW=$(magick "$T/title.png" -format '%w' info:); TITLEH=$(magick "$T/title.png" -format '%h' info:)

# the menu: a card as the desktop's lists (16 px pieces: GRUB keeps that much room inside them)
magick -size 40x40 xc:none -fill "$GLASS" -stroke "$LINE" -strokewidth 1 -draw 'roundrectangle 0.5,0.5 39.5,39.5 10,10' "$T/card.png"
for p in nw:16x16+0+0 n:8x16+16+0 ne:16x16+24+0 w:16x8+0+16 c:8x8+16+16 e:16x8+24+16 sw:16x16+0+24 s:8x16+16+24 se:16x16+24+24; do
  piece "$T/card.png" "${p#*:}" "$OUT/grub/card_${p%%:*}.png"
done
# the chosen line: Glyde's selection (the glass, a touch of the accent), a 36 px row with 8 px round ends.
# Only the sides and the middle, each exactly one row tall: GRUB moves the chosen row's words down by
# the height of the top pieces, so there are none
SEL=$(mixc "$GLASS2" "$A" 0.07)
magick -size 36x36 xc:none -fill "$SEL" -draw 'roundrectangle 0,0 35,35 8,8' "$T/sel.png"
for p in w:8x36+0+0 c:20x36+8+0 e:8x36+28+0; do
  piece "$T/sel.png" "${p#*:}" "$OUT/grub/select_${p%%:*}.png"
done

printf 'ACCENT=%s\nTITLE_W=%s\nTITLE_H=%s\n' "$A" "$TITLEW" "$TITLEH" > "$OUT/grub/sizes.txt"
echo "pictures made in $OUT (accent $A)"
