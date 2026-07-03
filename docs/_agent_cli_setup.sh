#!/usr/bin/env bash
# Minimal demo repo for docs/agent-cli.md — git init + `ticketry init`, no
# tickets. The test blocks in that doc create everything they need.
set -euo pipefail

DEMO="${DEMO:-$(mktemp -d)}"

g() { git -C "$DEMO" "$@"; }

git init -q -b master "$DEMO"
g config user.name  "Nate"
g config user.email "nate@example.com"
g commit -q --no-verify --allow-empty -m "init"

( cd "$DEMO" && ticketry init >/dev/null 2>&1 )
g add -A
g commit -q --no-verify -m "chore: ticketry init"

echo "$DEMO"
