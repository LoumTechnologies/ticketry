---
id: 06bbbb5b-e552-43d3-a57f-25a7a75b9053
slug: task-47
status: done
title: 'macOS Finder Sync Extension: status, assignee, priority, labels columns for .task.md files'
relations:
  contains:
  - b6f14ee8-15f7-4f27-ad87-786b1e2aab20
depends_on:
- 37bc7ecd-e1eb-437a-a022-26f92c82eaef
created_at: 2026-05-21T11:16:46.292365765Z
updated_at: 2026-06-16T12:00:00Z
---

## Implementation

Added a macOS Finder integration under `integrations/macos-finder/` that
surfaces **Status**, **Assignee**, **Priority**, and **Labels** for ticketry
entity files (`*.task.md`, `*.milestone.md`, `*.doc.md`, `*.decision.md`).

### Chosen approach

Finder list-view columns require Spotlight-indexed metadata, so the primary
path is a **Spotlight Metadata Importer** (`TicketryMetadataImporter.mdimporter`)
with custom `MDItem` keys registered in `Schema/schema.xml`. A **Finder Sync
extension** (`TicketryFinderSync.appex`) adds status badge overlays. Both call
`ticketry-meta-cli`.

### Components

- **`integrations/macos-finder/TicketryMetadataImporter/importer.m`** — Spotlight
  importer; runs `ticketry-meta-cli` and sets four `com_ticketry_*` MDItem keys.
- **`integrations/macos-finder/TicketryFinderSync/FinderSync.swift`** — Finder
  Sync extension for status badges on ticket files.
- **`integrations/macos-finder/Sources/TicketryFinderShared/`** — shared Swift
  library (CLI helper, filename detection, MDItem mapping).
- **`integrations/macos-finder/ticketry_meta_attributes.py`** — cross-platform
  test helpers (filename detection, MDItem mapping, CLI integration).
- **`integrations/macos-finder/TicketryFinder.xcodeproj`** + **`install.sh`** +
  **`README.md`** — Xcode build/sign/install steps.

### Tests

- Rust: `cargo test -p ticketry-meta-cli` (column mapping + CLI contract).
- Python: `python3 -m unittest discover -s integrations/macos-finder/tests`
  (11 tests; no macOS required).
- Swift: `swift test` in `integrations/macos-finder` (mapping unit tests on macOS).

### Install (summary)

```bash
cargo install --path crates/ticketry-meta-cli
cd integrations/macos-finder
bash install.sh
```

Restart Finder and enable the four **Ticketry** columns in list view. See README
for MDItem key → Finder column mapping.