#!/usr/bin/env bash
# Build Glyde OS's installer ISO: a live USB that starts straight into Glyde, with "Install Glyde OS".
#
#   sudo iso/build.sh [OUT_DIR]          (default: iso/out)
#   GLYDE_PREBUILT=/path/to/glyde sudo -E iso/build.sh    (use an already built compositor)
#
# Needs Arch Linux with archiso, base-devel, git and cargo. Builds the glyde package (and the
# Orbitron font from the AUR) as the user who ran sudo, into a package repository that goes onto
# the ISO (/opt/glyde/repo) for the installer. The ISO is Arch's own "releng" profile with
# Glyde's changes (iso/airootfs): NetworkManager instead of iwd/networkd, greetd logging the live
# user "glyde" straight into Glyde, which opens the installer.
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo "run with sudo" >&2; exit 1; }
BUILDER=${SUDO_USER:-}
[ -n "$BUILDER" ] && [ "$BUILDER" != root ] || { echo "run with sudo from your own user (makepkg won't run as root)" >&2; exit 1; }
SRC="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$SRC/iso/out}"
WORK="${GLYDE_ISO_WORK:-/var/tmp/glyde-iso}"
RELENG=/usr/share/archiso/configs/releng
[ -d "$RELENG" ] || { echo "install archiso first" >&2; exit 1; }
as_builder() { sudo -u "$BUILDER" env PKGDEST="$WORK/repo" GLYDE_PREBUILT="${GLYDE_PREBUILT:-}" "$@"; }

echo "== Glyde's packages"
rm -rf "$WORK"
mkdir -p "$WORK/repo" "$WORK/aur"
chown -R "$BUILDER" "$WORK"
# the font Glyde's lettering uses (OFL), from the AUR
as_builder git clone -q https://aur.archlinux.org/ttf-orbitron.git "$WORK/aur/ttf-orbitron"
(cd "$WORK/aur/ttf-orbitron" && as_builder makepkg -d -f --noconfirm >/dev/null)
(cd "$SRC/packaging/glyde" && as_builder makepkg -d -f --noconfirm)
rm -rf "$SRC/packaging/glyde/src" "$SRC/packaging/glyde/pkg"
# the period photos (a package of their own)
(cd "$SRC/packaging/glyde-era-photos" && as_builder makepkg -d -f --noconfirm >/dev/null)
rm -rf "$SRC/packaging/glyde-era-photos/src" "$SRC/packaging/glyde-era-photos/pkg"
# Glyde Browser takes 1.5 h to build: the one published in Glyde's repository (the website's
# folder, or else downloaded from it)
SITE_REPO="${GLYDE_SITE_REPO:-$(getent passwd "$BUILDER" | cut -d: -f6)/Work/glyde-site/repo/x86_64}"
B=$(ls -t "$SITE_REPO"/glyde-browser-[0-9]*.pkg.tar.zst 2>/dev/null | head -1)
if [ -n "$B" ]; then
    cp "$B" "$WORK/repo/"
else
    B=$(curl -fsSL https://glyde-os.github.io/repo/x86_64/glyde.db | bsdtar -xOf - '*/desc' | awk '/^%FILENAME%/{getline; print}' | grep '^glyde-browser-' | head -1)
    [ -n "$B" ] || { echo "Glyde Browser isn't in Glyde's repository" >&2; exit 1; }
    as_builder curl -fsSL -o "$WORK/repo/$B" "https://glyde-os.github.io/repo/x86_64/$B"
fi
repo-add -q "$WORK/repo/glyde.db.tar.gz" "$WORK/repo"/*.pkg.tar.zst

echo "== the profile"
P="$WORK/profile"
cp -r "$RELENG" "$P"
cp -a "$SRC/iso/airootfs/." "$P/airootfs/"
# the key Glyde's packages are signed with, for the installed system (glyde-install)
install -Dm644 "$SRC/packaging/keys/glyde.asc" "$P/airootfs/usr/local/share/glyde-install/glyde.asc"
install -Dm644 "$SRC/packaging/keys/glyde.fpr" "$P/airootfs/usr/local/share/glyde-install/glyde.fpr"
mkdir -p "$P/airootfs/opt/glyde"
cp -r "$WORK/repo" "$P/airootfs/opt/glyde/repo"

# what the ISO is called, and who made it
sed -i -E \
    -e 's|^iso_name=.*|iso_name="glyde"|' \
    -e 's|^iso_label=.*|iso_label="GLYDE_$(date --date="@${SOURCE_DATE_EPOCH:-$(date +%s)}" +%Y%m)"|' \
    -e 's|^iso_publisher=.*|iso_publisher="Glyde OS"|' \
    -e 's|^iso_application=.*|iso_application="Glyde OS live and installer"|' \
    "$P/profiledef.sh"
sed -i '/^file_permissions=(/a\  ["/etc/sudoers.d/glyde-live"]="0:0:440"\n  ["/usr/local/bin/glyde-install"]="0:0:755"\n  ["/usr/local/bin/glyde-installer"]="0:0:755"\n  ["/usr/local/bin/glyde-live-setup"]="0:0:755"' "$P/profiledef.sh"

# the packages: Glyde, and NetworkManager for the network
sed -i -E '/^(cloud-init|clonezilla)$/d' "$P/packages.x86_64"
printf "%s\n" glyde ttf-orbitron networkmanager gparted >> "$P/packages.x86_64"
# Glyde's repository, for building the ISO
sed -i "/^\[core\]/i [glyde]\nSigLevel = Optional TrustAll\nServer = file://$WORK/repo\n" "$P/pacman.conf"

# the services: NetworkManager, bluetooth, greetd (not iwd, networkd, cloud-init, root's autologin)
S="$P/airootfs/etc/systemd/system"
rm -f "$S/multi-user.target.wants/iwd.service" "$S/multi-user.target.wants/systemd-networkd.service" \
      "$S/sockets.target.wants/systemd-networkd.socket" "$S/network-online.target.wants/systemd-networkd-wait-online.service" \
      "$S/dbus-org.freedesktop.network1.service"
rm -rf "$S/cloud-init.target.wants" "$S/getty@tty1.service.d" "$S/systemd-networkd-wait-online.service.d"
ln -sf /usr/lib/systemd/system/NetworkManager.service "$S/multi-user.target.wants/NetworkManager.service"
ln -sf /usr/lib/systemd/system/NetworkManager-dispatcher.service "$S/dbus-org.freedesktop.nm-dispatcher.service"
mkdir -p "$S/network-online.target.wants" "$S/bluetooth.target.wants"
ln -sf /usr/lib/systemd/system/NetworkManager-wait-online.service "$S/network-online.target.wants/NetworkManager-wait-online.service"
ln -sf /usr/lib/systemd/system/bluetooth.service "$S/bluetooth.target.wants/bluetooth.service"
ln -sf /usr/lib/systemd/system/bluetooth.service "$S/dbus-org.bluez.service"
ln -sf /usr/lib/systemd/system/greetd.service "$S/display-manager.service"

# the boot menu's words
for f in "$P"/efiboot/loader/entries/*.conf "$P"/syslinux/*.cfg "$P"/grub/*.cfg; do
    sed -i -e 's/Arch Linux install medium/Glyde OS/g' -e 's/Arch Linux/Glyde OS/g' "$f"
done
# the live system's space for what is written: archiso gives 256 MB, which a browser's first start
# and a few downloads fill (and then nothing works); 1 GB (only what is used is taken from the memory)
for f in "$P"/efiboot/loader/entries/*.conf "$P"/syslinux/*.cfg "$P"/grub/*.cfg; do
    sed -i -E 's/(archisobasedir=[^ ]+)/\1 cow_spacesize=1G/' "$f"
done
grep -q cow_spacesize "$P"/efiboot/loader/entries/*.conf || { echo "cow_spacesize did not go in" >&2; exit 1; }
# Glyde's picture behind the old-PC (BIOS) boot menu: Arch's logo is Arch's trademark, not for other systems
install -m644 "$SRC/iso/syslinux-splash.png" "$P/syslinux/splash.png"

echo "== the ISO (mkarchiso: a while)"
mkdir -p "$OUT"
mkarchiso -v -w "$WORK/build" -o "$OUT" "$P"
chown -R "$BUILDER" "$OUT"
rm -rf "$WORK"
ls -lh "$OUT"/glyde-*.iso
