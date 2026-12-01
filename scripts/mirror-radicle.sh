#!/usr/bin/env bash
# Mirror this repo's main branch and tags to Radicle (peer-to-peer git).
#
# Runs on a maintainer's Linux or macOS machine with Radicle installed
# (https://radicle.dev, `rad auth` done, node running: `rad node start`).
# Safe to run from cron or a systemd timer; it only pushes public history.
#
# First time only, inside a clone of the repo:
#   rad init --name open-recomp --description "Shared knowledge for console recomp agents" \
#            --default-branch main --public
#
# Note (2026-12): Radicle disclosed that node-to-node traffic is unencrypted
# and peer authentication is broken until a breaking release ships. That is
# acceptable for a public mirror of public history; never mirror anything
# private this way. See docs/RESILIENCE.md.
set -euo pipefail

command -v rad >/dev/null || { echo "rad not found: install Radicle from https://radicle.dev" >&2; exit 1; }
cd "$(git rev-parse --show-toplevel)"
git remote get-url rad >/dev/null 2>&1 || {
  echo "this clone isn't on Radicle yet; run 'rad init' once (see the top of this script)" >&2
  exit 1
}

git fetch --quiet --tags origin main
git push --quiet rad "refs/remotes/origin/main:refs/heads/main"
git push --quiet rad --tags
rad sync --announce
echo "mirrored $(git rev-parse --short origin/main) to $(rad inspect 2>/dev/null || echo Radicle)"
