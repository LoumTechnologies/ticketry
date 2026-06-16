#!/usr/bin/env bash
# Generate TicketryFinder.xcodeproj from project.yml (macOS + XcodeGen only).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

if ! command -v xcodegen >/dev/null 2>&1; then
  echo "xcodegen is required. Install with: brew install xcodegen" >&2
  exit 1
fi

cd "$ROOT_DIR"
xcodegen generate
echo "Generated $ROOT_DIR/TicketryFinder.xcodeproj"