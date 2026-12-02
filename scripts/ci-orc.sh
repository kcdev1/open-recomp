#!/usr/bin/env bash
# CI helper: put orc at target/release/orc. Uses the latest release's prebuilt
# Linux binary (checksum-verified) when crates/ is unchanged since that
# release, so most workflow runs skip the Rust build; builds otherwise.
set -euo pipefail
repo="${GITHUB_REPOSITORY:?}"
out=target/release
mkdir -p "$out"
tag="$(gh release view --repo "$repo" --json tagName --jq .tagName 2>/dev/null || true)"
if [ -n "$tag" ] \
   && git fetch -q --depth=1 origin "+refs/tags/$tag:refs/tags/$tag" 2>/dev/null \
   && git diff --quiet "$tag" HEAD -- crates Cargo.toml Cargo.lock; then
  tmp="$(mktemp -d)"
  asset=orc-x86_64-unknown-linux-musl.tar.gz
  gh release download "$tag" --repo "$repo" --dir "$tmp" --pattern "$asset" --pattern SHA256SUMS
  (cd "$tmp" && grep " $asset\$" SHA256SUMS | sha256sum -c --quiet -)
  tar xzf "$tmp/$asset" -C "$out"
  echo "using prebuilt orc $tag ($("$out/orc" --version))"
else
  echo "crates changed since ${tag:-the last release}: building orc"
  cargo build --release --locked -p orc
fi
