# macOS Finder integration for ticketry

macOS integration that surfaces **Status**, **Assignee**, **Priority**, and **Labels**
for ticketry entity files (`*.task.md`, `*.milestone.md`, `*.doc.md`, `*.decision.md`).

Parsing is delegated to [`ticketry-meta`](../../crates/ticketry-meta/) via
[`ticketry-meta-cli`](../../crates/ticketry-meta-cli/), matching the
[Nautilus](../nautilus/) and [Dolphin](../dolphin/) integrations.

## Chosen approach

Finder does not support arbitrary custom list-view columns from a **Finder Sync**
extension alone. This scaffold therefore uses two complementary pieces:

| Component | Role |
|-----------|------|
| **Spotlight Metadata Importer** (`TicketryMetadataImporter.mdimporter`) | Primary path for **Finder columns**. Extracts four custom `MDItem` attributes and registers them via `Schema/schema.xml`. |
| **Finder Sync extension** (`TicketryFinderSync.appex`) | Secondary UX: **status badge** overlays on ticket filenames in observed folders. |
| **`ticketry-meta-cli`** | Shared parser invoked by both bundles (and by cross-platform Python tests). |

A Quick Look preview extension was not included in the MVP; metadata columns and
badges cover the acceptance criteria.

### Registered Finder / Spotlight attributes

| Ticket field | MDItem key | Finder column label |
|--------------|------------|---------------------|
| Status | `com_ticketry_status` | Ticketry Status |
| Assignee | `com_ticketry_assignee` | Ticketry Assignee |
| Priority | `com_ticketry_priority` | Ticketry Priority |
| Labels | `com_ticketry_labels` | Ticketry Labels |

## Requirements (macOS)

- **macOS 13+** with Xcode 15+.
- **`ticketry-meta-cli`** on `PATH` (or set `TICKETRY_META_CLI` to its full path).
- Optional: [XcodeGen](https://github.com/yonaskolb/XcodeGen) to generate the Xcode project from `project.yml`.

## Repository layout

```
integrations/macos-finder/
├── Package.swift                 # Shared Swift library (CLI helper + MDItem mapping)
├── project.yml                   # XcodeGen spec → TicketryFinder.xcodeproj
├── Schema/schema.xml             # Custom MDItem attribute schema
├── TicketryFinder/               # Minimal host app (required for signing)
├── TicketryFinderSync/           # Finder Sync extension (badges)
├── TicketryMetadataImporter/     # Spotlight metadata importer (columns)
├── ticketry_meta_attributes.py   # Cross-platform mapping tests (Linux CI)
└── tests/
```

## Build

From the repository root:

```bash
# Build the metadata CLI helper
cargo install --path crates/ticketry-meta-cli

cd integrations/macos-finder

# Generate the Xcode project (first time on macOS)
brew install xcodegen   # if needed
bash scripts/generate-xcodeproj.sh

# Build all targets
xcodebuild -project TicketryFinder.xcodeproj -scheme TicketryFinder -configuration Release build

# Shared Swift package (mapping unit tests on macOS)
swift test
```

Open `TicketryFinder.xcodeproj` in Xcode to sign with your Development Team before
installing on a local machine.

## Install

```bash
bash integrations/macos-finder/install.sh
```

This script:

1. Builds the host app, Finder Sync extension, and metadata importer.
2. Copies the Finder Sync appex to `~/Library/Application Support/Ticketry/`.
3. Installs the metadata importer to `/Library/Spotlight/` and schema to `/Library/Metadata/Ticketry/`.
4. Reloads the importer via `mdimport -r`.

After install:

1. Restart Finder (`Option`-click Finder icon → Relaunch, or `killall Finder`).
2. In Finder list view: **View → as Columns**, then right-click a column header and enable the four **Ticketry** columns.
3. Re-index ticket folders if needed: `mdimport /path/to/your/work/tree`.

### Manual install

Copy build products from `build/DerivedData/Build/Products/Release/`:

- `TicketryFinder.app/Contents/PlugIns/TicketryFinderSync.appex` → `~/Library/Application Support/Ticketry/`
- `TicketryMetadataImporter.mdimporter` → `/Library/Spotlight/`
- `Schema/schema.xml` → `/Library/Metadata/Ticketry/schema.xml`

Enable the Finder Sync extension in **System Settings → Privacy & Security → Extensions → Finder Extensions**.

## How it works

1. Spotlight selects `TicketryMetadataImporter` for Markdown / plain-text UTIs.
2. `GetMetadataForFile` checks the filename suffix, runs `ticketry-meta-cli <path>`, and sets four `MDItem` keys.
3. Finder reads indexed metadata and can show the registered columns.
4. The Finder Sync extension watches configured directories and sets a badge identifier from ticket `status`.

## Configuration

| Variable | Purpose |
|----------|---------|
| `TICKETRY_META_CLI` | Full path to `ticketry-meta-cli` when it is not on `PATH` |

## Tests

Rust (column mapping + CLI contract):

```bash
cargo test -p ticketry-meta-cli
cargo test -p ticketry-meta
```

Python (filename detection, MDItem mapping, optional CLI integration — runs on Linux):

```bash
cargo build -p ticketry-meta-cli
python3 -m unittest discover -s integrations/macos-finder/tests -v
```

Swift (shared mapping logic — macOS only):

```bash
cd integrations/macos-finder && swift test
```

macOS / Xcode are not required for the Python and Rust tests.