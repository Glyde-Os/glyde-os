#!/usr/bin/env bash
# Glyde Browser into Glyde's package repository, next to glyde (see publish-repo.sh):
#     ~/Work/glyde-site/repo/x86_64/   ->   https://glyde-os.github.io/repo/x86_64
# The package makepkg made (packaging/glyde-browser, about 119 MB) is packed again more tightly
# (zstd -20, same contents: about 95 MB), because GitHub Pages takes no file over 100 MB.
# Then it is signed with the Glyde key (its password is asked in a window) and added to glyde.db.
# Nothing is published here: look, then commit and `git push` in the website folder.
#
#   tools/publish-browser.sh [package.pkg.tar.zst]      (as yourself; default: the newest one built)
set -euo pipefail
[ "$(id -u)" != 0 ] || { echo "run as yourself" >&2; exit 1; }
SRC="$(cd "$(dirname "$0")/.." && pwd)"
SITE="${SITE:-$HOME/Work/glyde-site}"
REPO="$SITE/repo/x86_64"
export GNUPGHOME="${GLYDE_GNUPGHOME:-$HOME/.local/share/glyde-signing}"
KEY="$(cat "$SRC/packaging/keys/glyde.fpr")"
gpg --list-secret-keys "$KEY" >/dev/null 2>&1 || { echo "the signing key $KEY isn't in $GNUPGHOME" >&2; exit 1; }
PKG="${1:-$(ls -t "$SRC"/packaging/glyde-browser/glyde-browser-[0-9]*-x86_64.pkg.tar.zst | head -1)}"
[ -f "$PKG" ] || { echo "no package: build it with makepkg in packaging/glyde-browser" >&2; exit 1; }
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
OUT="$W/$(basename "$PKG")"

echo "== packing $(basename "$PKG") tightly"
zstd -dc "$PKG" | zstd -q --ultra -20 -T0 -c > "$OUT"
[ "$(zstd -dc "$PKG" | sha256sum)" = "$(zstd -dc "$OUT" | sha256sum)" ] || { echo "contents differ" >&2; exit 1; }
size=$(stat -c %s "$OUT")
echo "   $((size / 1000000)) MB"
[ "$size" -lt 99000000 ] || { echo "still over GitHub Pages' 100 MB: it needs another place (a GitHub release)" >&2; exit 1; }

echo "== signing and adding (the key's password is asked in a window)"
gpg --yes -u "$KEY" --detach-sign "$OUT"
cp "$OUT" "$OUT.sig" "$REPO/"
repo-add -q -R -s -k "$KEY" "$REPO/glyde.db.tar.gz" "$REPO/$(basename "$OUT")"
# GitHub Pages serves no symlinks: real copies of the database
for f in glyde.db glyde.files glyde.db.sig glyde.files.sig; do
    [ -L "$REPO/$f" ] && cp --remove-destination "$(readlink -f "$REPO/$f")" "$REPO/$f"
done
rm -f "$REPO"/*.old "$REPO"/*.old.sig
ls -la "$REPO"
echo
echo "Ready in $REPO. To publish:  cd $SITE && git add repo && git commit -m 'Glyde Browser' && git push"
