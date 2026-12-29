#!/usr/bin/env bash
# Install Glyde as a login choice. Adds these files, changes nothing else:
#   /usr/local/bin/glyde, /usr/local/bin/glyde-session,
#   /usr/share/wayland-sessions/glyde.desktop,
#   /usr/share/xdg-desktop-portal/glyde-portals.conf (only read in a Glyde session),
#   /usr/local/share/glyde/hyprlock.conf (the screen lock's look),
#   the password window: /usr/local/bin/glyde-polkit,
#   Glyde's own apps: /usr/local/bin/glyde-{files,notes,pictures,music,store} with their
#   /usr/local/share/applications/glyde-*.desktop, /usr/local/lib/glyde/{glyde_ui.py,glyde_warm.py,apps/} (the apps and what they share)
#   and their logos, /usr/local/share/icons/hicolor/scalable/apps/os.glyde.*.svg
# (Glyde Browser is a package of its own, glyde-browser: Glyde's build of Firefox)
# Run as root:   pkexec tools/install.sh
# Remove again:  pkexec tools/install.sh --remove
# Remove what an older name left: --remove-old
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo "run as root (pkexec $0)" >&2; exit 1; }
SRC="$(cd "$(dirname "$0")/.." && pwd)"
PREFIX="${DESTDIR:-}"
gone() { # take away everything installed under a name
    rm -f "$PREFIX/usr/local/bin/$1" "$PREFIX/usr/local/bin/$1-session" \
          "$PREFIX/usr/share/wayland-sessions/$1.desktop" \
          "$PREFIX/usr/share/xdg-desktop-portal/$1-portals.conf" \
          "$PREFIX/usr/local/share/$1/hyprlock.conf" \
          "$PREFIX/usr/local/lib/$1/glyde_ui.py" "$PREFIX/usr/local/lib/$1/glyde_warm.py"
    rm -f "$PREFIX/usr/local/bin/$1-polkit" "$PREFIX/usr/local/bin/$1-picker" \
          "$PREFIX/usr/share/xdg-desktop-portal/portals/$1.portal" \
          "$PREFIX/usr/share/dbus-1/services/org.freedesktop.impl.portal.desktop.$1.service"
    for app in files notes pictures music store browser; do
        rm -f "$PREFIX/usr/local/bin/$1-$app" "$PREFIX/usr/local/share/applications/$1-$app.desktop"
        rm -f "$PREFIX/usr/local/lib/$1/apps/$1-$app/$1-$app"
        rmdir "$PREFIX/usr/local/lib/$1/apps/$1-$app" 2>/dev/null || true
        rm -f "$PREFIX/usr/local/share/icons/hicolor/scalable/apps/os.$1.${app^}.svg"
    done
    [ "$1" = glyde ] && rm -rf "$PREFIX/usr/share/glyde/era" "$PREFIX/usr/lib/tmpfiles.d/glyde.conf"
    rmdir "$PREFIX/usr/local/lib/$1/apps" 2>/dev/null || true
    rmdir "$PREFIX/usr/local/lib/$1" 2>/dev/null || true
    rmdir "$PREFIX/usr/local/share/$1" 2>/dev/null || true
    echo "$1 removed."
}
case "${1:-}" in
    --remove) gone glyde; exit 0 ;;
    # what was installed under the names it had before
    --remove-old) gone lowbeam; gone nightdrive; exit 0 ;;
esac
BIN="${GLYDE_BIN:-$SRC/compositor/target/release/glyde}"
[ -x "$BIN" ] || { echo "build first: $BIN missing" >&2; exit 1; }
install -Dm755 "$BIN" "$PREFIX/usr/local/bin/glyde"
install -Dm755 "$SRC/session/glyde-session" "$PREFIX/usr/local/bin/glyde-session"
install -Dm644 "$SRC/session/glyde.desktop" "$PREFIX/usr/share/wayland-sessions/glyde.desktop"
install -Dm644 "$SRC/session/glyde-portals.conf" "$PREFIX/usr/share/xdg-desktop-portal/glyde-portals.conf"
install -Dm644 "$SRC/session/glyde-hyprlock.conf" "$PREFIX/usr/local/share/glyde/hyprlock.conf"
install -Dm644 "$SRC/apps/glyde_ui.py" "$PREFIX/usr/local/lib/glyde/glyde_ui.py"
# the apps themselves are in /usr/local/lib/glyde/apps; what you start is glyde-open under their name,
# which gives the job to the app process that glyde_warm.py keeps ready
install -Dm644 "$SRC/apps/glyde_warm.py" "$PREFIX/usr/local/lib/glyde/glyde_warm.py"
for app in files notes pictures music store; do
    install -Dm755 "$SRC/apps/glyde-$app/glyde-$app" "$PREFIX/usr/local/lib/glyde/apps/glyde-$app/glyde-$app"
    install -Dm755 "$SRC/apps/glyde-open" "$PREFIX/usr/local/bin/glyde-$app"
    install -Dm644 "$SRC/apps/glyde-$app/glyde-$app.desktop" "$PREFIX/usr/local/share/applications/glyde-$app.desktop"
    install -Dm644 "$SRC/apps/icons/os.glyde.${app^}.svg" "$PREFIX/usr/local/share/icons/hicolor/scalable/apps/os.glyde.${app^}.svg"
done
# the first Glyde Browser (WebKit) is gone: the glyde-browser package (Firefox) took its place
rm -f "$PREFIX/usr/local/bin/glyde-browser" "$PREFIX/usr/local/share/applications/glyde-browser.desktop" \
      "$PREFIX/usr/local/share/icons/hicolor/scalable/apps/os.glyde.Browser.svg" \
      "$PREFIX/usr/share/polkit-1/actions/os.glyde.browser.policy"
# the period themes' photos (look/eras/photos/YEAR), and the folder where each driver's Glyde
# leaves its theme for the login screen: open to all like /tmp, each writes only their own
# (the glyde package leaves the photos to their own package, glyde-era-photos: GLYDE_NO_PHOTOS)
if [ -z "${GLYDE_NO_PHOTOS:-}" ]; then
    rm -rf "$PREFIX/usr/share/glyde/era"
    for d in "$SRC"/look/eras/photos/*/; do
        y=$(basename "$d"); install -d "$PREFIX/usr/share/glyde/era/$y"
        install -m644 "$d"*.jpg "$PREFIX/usr/share/glyde/era/$y/"
    done
fi
install -Dm644 /dev/stdin "$PREFIX/usr/lib/tmpfiles.d/glyde.conf" <<'TMP'
# Glyde: each driver's theme, for the login screen (src/greeter.rs)
d /var/lib/glyde/look 1777 root root -
TMP
[ -n "$PREFIX" ] || install -d -m1777 /var/lib/glyde/look
# the password window (polkit agent) in Glyde's look; the session starts it
install -Dm755 "$SRC/apps/glyde-polkit/glyde-polkit" "$PREFIX/usr/local/bin/glyde-polkit"
# the Open and Save windows (the portal's FileChooser), started by D-Bus when an app asks
install -Dm755 "$SRC/apps/glyde-picker/glyde-picker" "$PREFIX/usr/local/bin/glyde-picker"
install -Dm644 "$SRC/apps/glyde-picker/glyde.portal" "$PREFIX/usr/share/xdg-desktop-portal/portals/glyde.portal"
install -Dm644 "$SRC/apps/glyde-picker/org.freedesktop.impl.portal.desktop.glyde.service" "$PREFIX/usr/share/dbus-1/services/org.freedesktop.impl.portal.desktop.glyde.service"
update-desktop-database -q "$PREFIX/usr/local/share/applications" 2>/dev/null || true
# --with-x11: also the package that lets X11-only apps (VLC...) open
if [ "${1:-}" = --with-x11 ] && ! command -v xwayland-satellite >/dev/null; then
    pacman -S --needed --noconfirm xwayland-satellite || echo "xwayland-satellite could not be installed: X11-only apps won't open" >&2
fi
echo "Glyde installed: choose \"Glyde\" on the login screen."
