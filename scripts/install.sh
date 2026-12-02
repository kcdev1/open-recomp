#!/bin/sh
# Install the latest orc (open-recomp CLI + MCP server) on Linux or macOS.
#
#   curl -fsSL https://raw.githubusercontent.com/leonardochappuis/open-recomp/main/scripts/install.sh | sh
#
# Downloads the prebuilt binary from the latest GitHub release, checks its
# SHA-256 against the release's SHA256SUMS, and installs it to ~/.local/bin
# (override with ORC_INSTALL_DIR). Read it before running it; it's short.
set -eu

REPO="${ORC_REPO:-leonardochappuis/open-recomp}"
DIR="${ORC_INSTALL_DIR:-$HOME/.local/bin}"
BASE="https://github.com/$REPO/releases/latest/download"

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) TARGET=x86_64-unknown-linux-musl ;;
  Linux-aarch64 | Linux-arm64) TARGET=aarch64-unknown-linux-musl ;;
  Darwin-arm64) TARGET=aarch64-apple-darwin ;;
  Darwin-x86_64) TARGET=x86_64-apple-darwin ;;
  *) echo "No prebuilt orc for $(uname -s) $(uname -m). Build it: cargo install --locked --git https://github.com/$REPO orc" >&2; exit 1 ;;
esac

TMP="$(mktemp -d)"
trap 'rm -r "$TMP"' EXIT
FILE="orc-$TARGET.tar.gz"
echo "Downloading $FILE from $REPO ..."
curl -fsSL "$BASE/$FILE" -o "$TMP/$FILE"
curl -fsSL "$BASE/SHA256SUMS" -o "$TMP/SHA256SUMS"

EXPECTED="$(grep " $FILE\$" "$TMP/SHA256SUMS" | cut -d' ' -f1)"
if command -v sha256sum >/dev/null 2>&1; then ACTUAL="$(sha256sum "$TMP/$FILE" | cut -d' ' -f1)"; else ACTUAL="$(shasum -a 256 "$TMP/$FILE" | cut -d' ' -f1)"; fi
[ -n "$EXPECTED" ] && [ "$EXPECTED" = "$ACTUAL" ] || { echo "Checksum mismatch for $FILE; not installing." >&2; exit 1; }

tar xzf "$TMP/$FILE" -C "$TMP"
mkdir -p "$DIR"
install -m 755 "$TMP/orc" "$DIR/orc" 2>/dev/null || { cp "$TMP/orc" "$DIR/orc" && chmod 755 "$DIR/orc"; }
echo "Installed $("$DIR/orc" --version) to $DIR/orc"
case ":$PATH:" in *":$DIR:"*) ;; *) echo "Add $DIR to your PATH, e.g.: echo 'export PATH=\"$DIR:\$PATH\"' >> ~/.profile" ;; esac
command -v gh >/dev/null 2>&1 || echo "orc also needs the GitHub CLI: https://cli.github.com (then run: gh auth login)"
