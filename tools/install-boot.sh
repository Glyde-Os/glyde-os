#!/usr/bin/env bash
# Glyde's way into the desktop, from power-on:
#   menu    the boot menu hidden: GRUB waits 1 s showing nothing (Esc in that second shows it,
#           with "Glyde - Safe mode" still there)
#   splash  Glyde's boot splash (Plymouth theme "glyde": the wordmark and the accent's light),
#           from the start of Linux to the login, no boot text
#   login   Glyde itself as the login screen (greetd runs `glyde --greeter`) instead of SDDM;
#           if Glyde can't start there, greetd's text login comes up instead, so nobody is locked out
#
#   pkexec tools/install-boot.sh [menu] [splash] [login]    (nothing named: all three)
#   pkexec tools/install-boot.sh --undo                     (everything back as it was)
#
# Changes: /etc/default/grub (GRUB_TIMEOUT, GRUB_TIMEOUT_STYLE, GRUB_CMDLINE_LINUX_DEFAULT),
# /etc/mkinitcpio.conf (HOOKS: plymouth) and the initramfs, /usr/share/plymouth/themes/glyde,
# greetd (installed), /etc/greetd/config.toml, /etc/pam.d/greetd, /etc/glyde/greeter,
# /var/lib/glyde-greeter, /usr/local/bin/glyde-greeter, /etc/systemd/system/greetd.service, and which
# login screen starts (sddm -> greetd). Nothing is started now: it all takes effect at the next boot.
# First copies of every file changed are kept in /var/backups/glyde-start.
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo "run as root (pkexec $0)" >&2; exit 1; }
SRC="$(cd "$(dirname "$0")/.." && pwd)"
BK=/var/backups/glyde-start
GRUBD=/etc/default/grub
MKI=/etc/mkinitcpio.conf
THEME=/usr/share/plymouth/themes/glyde
UNIT=/etc/systemd/system/greetd.service
WHO=$(getent passwd "${PKEXEC_UID:-${SUDO_UID:-1000}}" | cut -d: -f6)

say() { echo "  $*"; }

keep() { # the first copy of a file, before Glyde touched it ("none" when there was none)
    local f="$1" name; name=$(echo "$1" | tr / _)
    mkdir -p "$BK"
    [ -e "$BK/$name" ] || [ -e "$BK/$name.none" ] && return 0
    if [ -e "$f" ]; then cp -a "$f" "$BK/$name"; else touch "$BK/$name.none"; fi
}
put_back() {
    local f="$1" name; name=$(echo "$1" | tr / _)
    if [ -e "$BK/$name" ]; then cp -a "$BK/$name" "$f"
    elif [ -e "$BK/$name.none" ]; then rm -f "$f"; fi
}

grub_set() { # KEY VALUE in /etc/default/grub
    if grep -qE "^#?\s*$1=" "$GRUBD"; then sed -i -E "s|^#?\s*$1=.*|$1=$2|" "$GRUBD"; else echo "$1=$2" >> "$GRUBD"; fi
}

grub_config() {
    command -v grub-mkconfig >/dev/null || return 0
    grub-mkconfig -o /boot/grub/grub.cfg.new >/dev/null 2>&1 || { echo "grub-mkconfig failed: the boot menu was left as it was" >&2; rm -f /boot/grub/grub.cfg.new; return 1; }
    mv -f /boot/grub/grub.cfg.new /boot/grub/grub.cfg
}

initramfs() {
    echo "  making the initramfs (a minute)..."
    mkinitcpio -P >/tmp/glyde-mkinitcpio.log 2>&1
}

# ---- undo

if [ "${1:-}" = --undo ]; then
    [ -d "$BK" ] || { echo "nothing of Glyde's start is installed"; exit 0; }
    echo "Putting the start back as it was:"
    # the login screen first: the one that was there starts again
    if [ -f "$BK/display-manager" ]; then
        systemctl disable greetd.service >/dev/null 2>&1 || true
        dm=$(cat "$BK/display-manager")
        [ -n "$dm" ] && systemctl enable "$dm" >/dev/null 2>&1 && say "login screen: $dm again"
    fi
    rm -f "$UNIT"; systemctl daemon-reload
    put_back /etc/greetd/config.toml
    put_back /etc/pam.d/greetd
    rm -f /usr/local/bin/glyde-greeter; rm -rf /etc/glyde/greeter
    put_back "$GRUBD"
    if [ -e "$BK/$(echo $MKI | tr / _)" ]; then
        put_back "$MKI"
        [ -f "$BK/plymouth-theme" ] && plymouth-set-default-theme "$(cat "$BK/plymouth-theme")" 2>/dev/null || true
        initramfs || { echo "mkinitcpio failed: see /tmp/glyde-mkinitcpio.log" >&2; exit 1; }
    fi
    grub_config
    rm -rf "$THEME"
    rm -rf "$BK"
    echo "Done: the next boot is as it was before."
    exit 0
fi

PARTS=("$@")
[ ${#PARTS[@]} -eq 0 ] && PARTS=(menu splash login)
want() { local p; for p in "${PARTS[@]}"; do [ "$p" = "$1" ] && return 0; done; return 1; }
for p in "${PARTS[@]}"; do case "$p" in menu|splash|login) ;; *) echo "unknown part: $p (menu, splash, login)" >&2; exit 1 ;; esac; done

# everything that may be needed, before anything is changed
if want login && ! pacman -Q greetd greetd-agreety >/dev/null 2>&1; then
    echo "Installing greetd..."
    pacman -S --needed --noconfirm greetd greetd-agreety >/dev/null
fi
if want login; then
    [ -x /usr/local/bin/glyde ] || { echo "Glyde isn't installed (tools/install.sh first)" >&2; exit 1; }
    getent passwd greeter >/dev/null || { echo "greetd's user 'greeter' is missing" >&2; exit 1; }
fi
if want splash; then
    command -v plymouth-set-default-theme >/dev/null || pacman -S --needed --noconfirm plymouth >/dev/null
    # the pictures, in the user's accent
    NAME=$(sed -n 's/^accent *= *//p' "$WHO/.config/glyde/glyde.conf" 2>/dev/null | head -1)
    PICS=$(mktemp -d)
    SPLASH_OUT="$PICS" "$SRC/look/make-splash.sh" "${NAME:-red}" >/dev/null
fi

keep "$GRUBD"
echo "Glyde's start:"

# ---- menu
if want menu; then
    grub_set GRUB_TIMEOUT 1
    grub_set GRUB_TIMEOUT_STYLE hidden
    say "boot menu: hidden (Esc during the first second shows it)"
fi

# ---- splash
if want splash; then
    keep "$MKI"
    [ -f "$BK/plymouth-theme" ] || plymouth-set-default-theme > "$BK/plymouth-theme" 2>/dev/null || echo bgrt > "$BK/plymouth-theme"
    mkdir -p "$THEME"
    cp "$SRC"/look/plymouth/glyde/glyde.{plymouth,script} "$PICS"/{wordmark,line,glow}.png "$THEME/"
    rm -rf "$PICS"
    plymouth-set-default-theme glyde
    # the plymouth hook, after udev (or systemd)
    if ! grep -qE '^HOOKS=.*\bplymouth\b' "$MKI"; then
        if grep -qE '^HOOKS=.*\budev\b' "$MKI"; then sed -i -E '/^HOOKS=/ s/\budev\b/udev plymouth/' "$MKI"
        else sed -i -E '/^HOOKS=/ s/\bsystemd\b/systemd plymouth/' "$MKI"; fi
    fi
    grep -qE '^HOOKS=.*\bplymouth\b' "$MKI" || { echo "couldn't add plymouth to HOOKS in $MKI" >&2; put_back "$MKI"; exit 1; }
    # the kernel shows the splash: `splash`, and no plymouth.enable=0
    line=$(sed -n 's/^GRUB_CMDLINE_LINUX_DEFAULT="\(.*\)"$/\1/p' "$GRUBD")
    line=$(echo " $line " | sed -E 's/ plymouth\.enable=0 / /g; s/ splash / /g; s/^ +//; s/ +$//')
    grub_set GRUB_CMDLINE_LINUX_DEFAULT "\"$line splash\""
    if ! initramfs; then
        echo "mkinitcpio failed (see /tmp/glyde-mkinitcpio.log): putting HOOKS and the kernel options back" >&2
        put_back "$MKI"; put_back "$GRUBD"; initramfs || true
        exit 1
    fi
    say "boot splash: Glyde (initramfs made again)"
fi

# ---- login
if want login; then
    keep /etc/greetd/config.toml
    keep /etc/pam.d/greetd
    # the login screen's own settings: the user's look and keyboard, nothing of theirs that runs
    mkdir -p /etc/glyde/greeter/glyde
    UC="$WHO/.config/glyde/glyde.conf"
    pick() { sed -n "s/^$1 *= *//p" "$UC" 2>/dev/null | head -1; }
    {
        echo "# Glyde's login screen (written by tools/install-boot.sh from your own settings)"
        echo "wallpaper = live:drive"
        echo "accent = $(pick accent || true)"
        echo "keyboard = $(pick keyboard || true)"
        echo "mod = $(pick mod || true)"
        echo "dash = $(pick dash || true)"
        echo "dash_clear = $(pick dash_clear || true)"
        echo "screens = $(pick screens || true)"
        echo "ignition = on"
        echo "dashboard = off"
        echo "music = off"
        echo "weather ="
        echo "dress = off"
        echo "updates = off"
        echo "axel_voice = off"
        echo "lock_after = 0"
        echo "resume = off"
    } | sed -E '/= *$/{/^weather/!d}' > /etc/glyde/greeter/glyde/glyde.conf
    chmod -R a+rX /etc/glyde
    install -d -o greeter -g greeter -m 700 /var/lib/glyde-greeter
    cat > /usr/local/bin/glyde-greeter <<'G'
#!/bin/sh
# greetd's greeter: Glyde's road asks for the password. If Glyde can't start, greetd's own text
# login comes up instead, so nobody is locked out.
export XDG_CONFIG_HOME=/etc/glyde/greeter XDG_STATE_HOME=/var/lib/glyde-greeter \
       XDG_CACHE_HOME=/var/lib/glyde-greeter/cache XDG_DATA_HOME=/var/lib/glyde-greeter/data
unset WAYLAND_DISPLAY DISPLAY
start=$(date +%s)
glyde --greeter >/var/lib/glyde-greeter/greeter.log 2>&1 && exit 0
[ $(( $(date +%s) - start )) -lt 20 ] && exec agreety --cmd /usr/local/bin/glyde-session
exit 1
G
    chmod 755 /usr/local/bin/glyde-greeter
    mkdir -p /etc/greetd
    cat > /etc/greetd/config.toml <<'C'
# Glyde: greetd runs Glyde as the login screen (tools/install-boot.sh; --undo puts back what was here)
[terminal]
vt = 1

[default_session]
command = "/usr/local/bin/glyde-greeter"
user = "greeter"
C
    # the same as SDDM's: the keyring opens with the login
    cat > /etc/pam.d/greetd <<'P'
#%PAM-1.0
# Glyde: as SDDM's, so the GNOME keyring opens with the login
auth        include     system-login
-auth       optional    pam_gnome_keyring.so
-auth       optional    pam_kwallet5.so

account     include     system-login

password    include     system-login
-password   optional    pam_gnome_keyring.so    use_authtok

session     optional    pam_keyinit.so          force revoke
session     include     system-login
-session    optional    pam_gnome_keyring.so    auto_start
-session    optional    pam_kwallet5.so         auto_start
P
    # greetd's unit, as GDM's: the splash stays on the screen until Glyde draws over it. (greetd's
    # own waits for plymouth-quit-wait, which waits for the splash to end: that would never come,
    # and a drop-in can't take an After= away, so this one replaces it.)
    cat > "$UNIT" <<'D'
# Glyde (tools/install-boot.sh): greetd, the boot splash kept until the login screen draws over it
[Unit]
Description=Greeter daemon
After=systemd-user-sessions.service getty@tty1.service plymouth-start.service
Conflicts=getty@tty1.service plymouth-quit.service
OnFailure=plymouth-quit.service

[Service]
Type=simple
ExecStartPre=-/usr/bin/plymouth quit --retain-splash
ExecStart=/usr/bin/greetd
IgnoreSIGPIPE=no
SendSIGHUP=yes
TimeoutStopSec=30s
KeyringMode=shared
Restart=always
RestartSec=1
StartLimitBurst=5
StartLimitInterval=30

[Install]
Alias=display-manager.service
D
    systemctl daemon-reload
    if [ ! -f "$BK/display-manager" ]; then
        basename "$(readlink /etc/systemd/system/display-manager.service 2>/dev/null)" > "$BK/display-manager" 2>/dev/null || echo "" > "$BK/display-manager"
    fi
    dm=$(cat "$BK/display-manager")
    [ -n "$dm" ] && [ "$dm" != greetd.service ] && systemctl disable "$dm" >/dev/null 2>&1
    systemctl enable greetd.service >/dev/null 2>&1
    systemctl daemon-reload
    say "login screen: Glyde (greetd; ${dm:-nothing} switched off, not stopped)"
fi

grub_config
echo "Done. It all takes effect at the next boot. Undo: pkexec $0 --undo"
