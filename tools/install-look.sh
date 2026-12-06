#!/usr/bin/env bash
# Glyde's look before the desktop: the boot menu (GRUB theme) and the login screen (SDDM theme).
#   pkexec tools/install-look.sh          put it on (look/make-pictures.sh first)
#   pkexec tools/install-look.sh --undo   back to exactly what was there
# Changes: /boot/grub/themes/glyde, /usr/share/sddm/themes/glyde, /usr/share/icons/Glyde-Pointer,
# /etc/sddm.conf.d/20-glyde.conf,
# GRUB_THEME and GRUB_DISTRIBUTOR in /etc/default/grub (then grub-mkconfig). The pictures are drawn
# first, as the user, by look/make-pictures.sh (needs glyde built). Nothing else: no kernel
# options, no initramfs, no boot entries of its own. The first copy of /etc/default/grub is kept in
# /var/backups/glyde-look.
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo "run as root (pkexec $0)" >&2; exit 1; }
SRC="$(cd "$(dirname "$0")/.." && pwd)"
BK=/var/backups/glyde-look
GT=/boot/grub/themes/glyde
ST=/usr/share/sddm/themes/glyde
SC=/etc/sddm.conf.d/20-glyde.conf
CFG=/boot/grub/grub.cfg

grub_config() {
    command -v grub-mkconfig >/dev/null || return 0
    grub-mkconfig -o "$CFG.new" >/dev/null 2>&1 || { echo "grub-mkconfig failed: the boot menu was left as it was" >&2; rm -f "$CFG.new"; return 1; }
    mv -f "$CFG.new" "$CFG"
}

if [ "${1:-}" = --undo ]; then
    [ -f "$BK/grub" ] && cp -a "$BK/grub" /etc/default/grub
    rm -rf "$GT" "$ST" /usr/share/icons/Glyde-Pointer; rm -f "$SC"
    grub_config
    rm -rf "$BK"
    echo "Glyde's boot menu and login screen are off; what was there before is back."
    exit 0
fi

# the user's accent (Settings > Look)
accent_hex() {
    case "$1" in
        amber) echo "#ff8c14" ;; cyan) echo "#1ac7ff" ;; green) echo "#33eb6b" ;;
        violet) echo "#a86bff" ;; ice) echo "#d1e0ff" ;; pink) echo "#ff529e" ;;
        gold) echo "#ffcc38" ;; lime) echo "#adff2e" ;; teal) echo "#1ae6bd" ;;
        blue) echo "#4580ff" ;; magenta) echo "#f047ff" ;; *) echo "#ff2a1f" ;;
    esac
}
WHO=$(getent passwd "${PKEXEC_UID:-${SUDO_UID:-1000}}" | cut -d: -f6)
NAME=$(sed -n 's/^accent *= *//p' "$WHO/.config/glyde/glyde.conf" 2>/dev/null | head -1)
ACCENT=$(accent_hex "${NAME:-red}")

# the pictures, in that accent, drawn as the user (on the graphics chip: about a minute);
# or PICTURES=DIR, ones made before by look/make-pictures.sh DIR (a machine that can't draw them)
if [ -n "${PICTURES:-}" ]; then
    PIC=$PICTURES
    ACCENT=$(sed -n 's/^ACCENT=//p' "$PIC/grub/sizes.txt")
else
    WHOAMI=$(getent passwd "${PKEXEC_UID:-${SUDO_UID:-1000}}" | cut -d: -f1)
    PIC=$(mktemp -d); trap 'rm -rf "$PIC"' EXIT; chown "$WHOAMI" "$PIC"
    echo "drawing the road in $ACCENT..."
    runuser -u "$WHOAMI" -- "$SRC/look/make-pictures.sh" "$PIC" "$ACCENT" "$SRC/compositor/target/release/glyde" >/dev/null
fi
[ -f "$PIC/grub/sizes.txt" ] && [ -f "$PIC/sddm/road.mp4" ] && [ -f "$PIC/sddm/road-day.mp4" ] || { echo "the pictures weren't made" >&2; exit 1; }

# GRUB stops the boot at "Press any key" on a theme it can't read: numbers are whole, sizes known
if grep -nE '^\s*(left|top|width|height)\s*=\s*[0-9]*\.[0-9]' "$SRC/look/grub/glyde/theme.txt"; then
    echo "theme.txt: GRUB takes whole numbers only (above)" >&2; exit 1
fi

mkdir -p "$BK"
[ -f "$BK/grub" ] || cp -a /etc/default/grub "$BK/grub"

# ---- boot menu
font() { fc-match -f '%{file}' "$1" 2>/dev/null; }
rm -rf "$GT"; mkdir -p "$GT"
cp "$PIC"/grub/*.png "$GT/"
TEXT=$(font "Noto Sans")
for sz in 13 15; do grub-mkfont -s "$sz" -r 0x20-0x17f,0x2013-0x2026,0x2191-0x2193 -o "$GT/text_$sz.pf2" "$TEXT" 2>/dev/null; done
set_key() {
    if grep -qE "^#?\s*$1=" /etc/default/grub; then sed -i -E "s|^#?\s*$1=.*|$1=$2|" /etc/default/grub; else echo "$1=$2" >> /etc/default/grub; fi
}
# the theme, sized to its pictures and to the menu (one line for each entry at the top of grub.cfg)
. "$PIC/grub/sizes.txt"
fill_theme() {
    local n; n=$(grep -cE '^(menuentry|submenu) ' "$CFG" 2>/dev/null) || n=3; [ "$n" -ge 1 ] || n=1
    sed -e "s/@TITLE_W@/$TITLE_W/; s/@TITLE_H@/$TITLE_H/; s/@TITLE_HALF@/$((TITLE_W / 2))/" \
        -e "s/@MENU_TOP@/$((TITLE_H + 48))/; s/@MENU_H@/$((32 + n * 36))/" \
        "$SRC/look/grub/glyde/theme.txt" > "$GT/theme.txt"
    if grep -q '@[A-Z_]*@' "$GT/theme.txt"; then echo "theme.txt: something wasn't filled in" >&2; exit 1; fi
}
# (there before grub-mkconfig, which only names a theme it finds; again after, as the entries may change)
fill_theme
set_key GRUB_THEME "\"$GT/theme.txt\""
set_key GRUB_DISTRIBUTOR "\"Glyde\""
grub_config
fill_theme

# ---- login screen
rm -rf "$ST"; mkdir -p "$ST"
cp "$SRC"/look/sddm/glyde/{Main.qml,Road.qml,metadata.desktop,theme.conf} "$PIC"/sddm/{background.jpg,road.mp4,background-day.jpg,road-day.mp4} "$ST/"
printf '[General]\naccent=%s\n' "$ACCENT" > "$ST/theme.conf.user"
mkdir -p /etc/sddm.conf.d
# Glyde's pointer there too (the desktop draws the same arrow itself)
python3 "$SRC/look/make-pointer.py" /usr/share/icons >/dev/null
printf '# Glyde OS login screen (tools/install-look.sh; --undo takes it away)\n[Theme]\nCurrent=glyde\nCursorTheme=Glyde-Pointer\n' > "$SC"

echo "Glyde's boot menu and login screen are on (accent $ACCENT). Undo: pkexec $0 --undo"
