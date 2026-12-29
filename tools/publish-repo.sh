#!/usr/bin/env bash
# Glyde's package repository: how a fix reaches everybody who has Glyde OS installed.
# Builds the glyde package (and the Orbitron font it needs, from the AUR), signs both with the Glyde
# signing key and adds them to the repository in the website's folder:
#     ~/Work/glyde-site/repo/x86_64/   ->   https://glyde-os.github.io/repo/x86_64
# Nothing is published here: look, then commit and `git push` in the website folder.
# Installed systems have it in /etc/pacman.conf as [glyde] (glyde-install puts it there), and update
# from it with everything else (Glyde's updates, or pacman -Syu).
#
#   tools/publish-repo.sh            (as yourself, not root)
#   SITE=/other/site tools/publish-repo.sh
#
# The key lives in its own keyring, ~/.local/share/glyde-signing (made 2026-12-04, 5 years);
# packaging/keys/glyde.asc is its public half, which the installer trusts. It has a password: a
# window asks for it once (gpg-agent keeps it 10 minutes), so a copy of this PC's files alone can't
# sign an update.
set -euo pipefail
[ "$(id -u)" != 0 ] || { echo "run as yourself (makepkg won't run as root)" >&2; exit 1; }
SRC="$(cd "$(dirname "$0")/.." && pwd)"
SITE="${SITE:-$HOME/Work/glyde-site}"
REPO="$SITE/repo/x86_64"
export GNUPGHOME="${GLYDE_GNUPGHOME:-$HOME/.local/share/glyde-signing}"
KEY="$(cat "$SRC/packaging/keys/glyde.fpr")"
gpg --list-secret-keys "$KEY" >/dev/null 2>&1 || { echo "the signing key $KEY isn't in $GNUPGHOME" >&2; exit 1; }
[ -d "$SITE/.git" ] || { echo "no website folder at $SITE" >&2; exit 1; }
mkdir -p "$REPO"
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT

echo "== the font (ttf-orbitron, AUR)"
git clone -q https://aur.archlinux.org/ttf-orbitron.git "$W/ttf-orbitron"
(cd "$W/ttf-orbitron" && PKGDEST="$W/out" makepkg -d -f --noconfirm >/dev/null)

echo "== glyde"
(cd "$SRC/packaging/glyde" && PKGDEST="$W/out" makepkg -d -f --noconfirm)
rm -rf "$SRC/packaging/glyde/src" "$SRC/packaging/glyde/pkg"

echo "== the period photos (only when they are new: they are big and seldom change)"
PH="$(cd "$SRC/packaging/glyde-era-photos" && source ./PKGBUILD && echo "$pkgname-$pkgver-$pkgrel-any.pkg.tar.zst")"
if [ -f "$REPO/$PH" ]; then
    echo "   $PH is there already"
else
    (cd "$SRC/packaging/glyde-era-photos" && PKGDEST="$W/out" makepkg -d -f --noconfirm >/dev/null)
    rm -rf "$SRC/packaging/glyde-era-photos/src" "$SRC/packaging/glyde-era-photos/pkg"
fi

echo "== signing and adding (the key's password is asked in a window)"
for p in "$W/out"/*.pkg.tar.zst; do
    case "$p" in *-debug-*) continue ;; esac   # (symbols for debugging: not for users)
    gpg --yes -u "$KEY" --detach-sign "$p"
    cp "$p" "$p.sig" "$REPO/"
    # -R: the version it replaces goes; -s: the database is signed too
    repo-add -q -R -s -k "$KEY" "$REPO/glyde.db.tar.gz" "$REPO/$(basename "$p")"
done
# GitHub Pages serves no symlinks: real copies of the database
for f in glyde.db glyde.files glyde.db.sig glyde.files.sig; do
    [ -L "$REPO/$f" ] && cp --remove-destination "$(readlink -f "$REPO/$f")" "$REPO/$f"
done
rm -f "$REPO"/*.old "$REPO"/*.old.sig
cp "$SRC/packaging/keys/glyde.asc" "$SITE/repo/glyde.asc"
ls -la "$REPO"
echo
echo "Ready in $REPO. To publish:  cd $SITE && git add repo && git commit -m 'Glyde packages' && git push"
