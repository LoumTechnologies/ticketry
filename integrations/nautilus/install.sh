#!/usr/bin/env bash
# Install the Nautilus ticketry column extension for the current user.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
EXT_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/nautilus-python/extensions"

mkdir -p "$EXT_DIR"
install -m 0644 "$SCRIPT_DIR/ticketry-columns.py" "$EXT_DIR/"
install -m 0644 "$SCRIPT_DIR/ticketry_meta_columns.py" "$EXT_DIR/"

echo "Installed Nautilus extension to $EXT_DIR"
echo "Restart Nautilus (nautilus -q) after building ticketry-meta-cli:"
echo "  cargo install --path crates/ticketry-meta-cli"