#!/usr/bin/env bash
# Minimal demo repo for docs/getting-started.md — see that file for usage.
# Creates a git repo only; tests run `ticketry init` and subsequent commands.
set -euo pipefail

DEMO="${DEMO:-$(mktemp -d)}"

log() { echo "==> $*" >&2; }
g()   { git -C "$DEMO" "$@"; }
gc()  { g commit -q --no-verify "$@"; }

log "Initialising git repo at $DEMO"
git init -q -b master "$DEMO"
g config user.name  "Nate"
g config user.email "nate@example.com"
gc --allow-empty -m "init"

echo "$DEMO"