#!/usr/bin/env bash
# The boot splash's pictures, in the accent: look/build/plymouth/{wordmark,line,glow}.png
#   look/make-splash.sh [#rrggbb | accent name]   (default: the accent in ~/.config/glyde/glyde.conf)
# SPLASH_OUT=dir puts them there instead.
# Needs ImageMagick (magick) and the Orbitron font.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="${SPLASH_OUT:-$HERE/build/plymouth}"
accent_hex() {
    case "$1" in
        amber) echo "#ff8c14" ;; cyan) echo "#1ac7ff" ;; green) echo "#33eb6b" ;;
        violet) echo "#a86bff" ;; ice) echo "#d1e0ff" ;; pink) echo "#ff529e" ;;
        gold) echo "#ffcc38" ;; lime) echo "#adff2e" ;; teal) echo "#1ae6bd" ;;
        blue) echo "#4580ff" ;; magenta) echo "#f047ff" ;; *) echo "#ff2a1f" ;;
    esac
}
A="${1:-}"
case "$A" in \#*|"") ;; *) A=$(accent_hex "$A") ;; esac
if [ -z "$A" ]; then
    NAME=$(sed -n 's/^accent *= *//p' "${XDG_CONFIG_HOME:-$HOME/.config}/glyde/glyde.conf" 2>/dev/null | head -1)
    A=$(accent_hex "${NAME:-red}")
fi
FONT=$(fc-match -f '%{file}' Orbitron)
case "$FONT" in *rbitron*) ;; *) echo "the Orbitron font isn't installed" >&2; exit 1 ;; esac
mkdir -p "$OUT"
# GLYDE, wide apart, in the dash's light text colour
magick -background none -fill '#e8e4e0' -font "$FONT" -pointsize 160 -kerning 70 label:GLYDE -trim +repage \
    -bordercolor none -border 8 "$OUT/wordmark.png"
# the road line: the accent, dim, fading out at both ends
magick -size 1600x2 xc:"$A" \( -size 2x1600 gradient:white-black -rotate 90 -fx 'min(1,2*min(u,1-u))*0.55' \) \
    -alpha off -compose CopyOpacity -composite PNG32:"$OUT/line.png"
# the light that runs along it: bright in the middle, soft all round
magick -size 480x48 xc:"$A" \( -size 480x48 radial-gradient:white-black -evaluate pow 1.8 \) \
    -alpha off -compose CopyOpacity -composite PNG32:"$OUT/glow.png"
echo "$A" > "$OUT/accent.txt"
echo "splash pictures in $OUT (accent $A)"
