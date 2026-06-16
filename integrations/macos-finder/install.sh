#!/usr/bin/env bash
# Install Ticketry Finder Sync + Spotlight metadata importer (macOS only).
set -euo pipefail

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "This installer must be run on macOS." >&2
  exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BUILD_DIR="${BUILD_DIR:-$SCRIPT_DIR/build}"
CONFIGURATION="${CONFIGURATION:-Release}"

if [[ ! -d "$SCRIPT_DIR/TicketryFinder.xcodeproj" ]]; then
  if command -v xcodegen >/dev/null 2>&1; then
    bash "$SCRIPT_DIR/scripts/generate-xcodeproj.sh"
  else
    echo "TicketryFinder.xcodeproj not found. Run scripts/generate-xcodeproj.sh on macOS first." >&2
    exit 1
  fi
fi

echo "Building TicketryFinder ($CONFIGURATION)..."
xcodebuild \
  -project "$SCRIPT_DIR/TicketryFinder.xcodeproj" \
  -scheme TicketryFinder \
  -configuration "$CONFIGURATION" \
  -derivedDataPath "$BUILD_DIR/DerivedData" \
  build

PRODUCTS="$BUILD_DIR/DerivedData/Build/Products/$CONFIGURATION"
SYNC_SRC="$PRODUCTS/TicketryFinder.app/Contents/PlugIns/TicketryFinderSync.appex"
IMPORTER_SRC="$PRODUCTS/TicketryMetadataImporter.mdimporter"
SCHEMA_SRC="$SCRIPT_DIR/Schema/schema.xml"

if [[ ! -d "$SYNC_SRC" ]]; then
  echo "Finder Sync appex not found at $SYNC_SRC" >&2
  exit 1
fi
if [[ ! -d "$IMPORTER_SRC" ]]; then
  echo "Metadata importer not found at $IMPORTER_SRC" >&2
  exit 1
fi

SYNC_DEST="$HOME/Library/Application Support/Ticketry/TicketryFinderSync.appex"
IMPORTER_DEST="/Library/Spotlight/TicketryMetadataImporter.mdimporter"
SCHEMA_DEST="/Library/Metadata/Ticketry/schema.xml"

mkdir -p "$(dirname "$SYNC_DEST")"
ditto "$SYNC_SRC" "$SYNC_DEST"
echo "Installed Finder Sync extension to $SYNC_DEST"

echo "Installing metadata importer to $IMPORTER_DEST (may prompt for sudo)..."
sudo mkdir -p "$(dirname "$IMPORTER_DEST")"
sudo ditto "$IMPORTER_SRC" "$IMPORTER_DEST"

echo "Installing metadata schema to $SCHEMA_DEST (may prompt for sudo)..."
sudo mkdir -p "$(dirname "$SCHEMA_DEST")"
sudo install -m 0644 "$SCHEMA_SRC" "$SCHEMA_DEST"

echo "Rebuilding Spotlight index for ticket files (may take a moment)..."
sudo mdimport -r "$IMPORTER_DEST" || true

echo ""
echo "Done. Ensure ticketry-meta-cli is on PATH:"
echo "  cargo install --path crates/ticketry-meta-cli"
echo ""
echo "Restart Finder, then enable Ticketry columns in list view:"
echo "  View → as Columns → right-click a header → choose Ticketry Status / Assignee / Priority / Labels"