---
id: abcd24d3-cdac-479b-93c5-574d810d2226
slug: task-45
status: done
title: 'Dolphin (KDE) KFileMetaData extractor plugin: status, assignee, priority, labels for .task.md files'
relations:
  contains:
  - b6f14ee8-15f7-4f27-ad87-786b1e2aab20
depends_on:
- 37bc7ecd-e1eb-437a-a022-26f92c82eaef
created_at: 2026-05-21T11:16:40.697461478Z
updated_at: 2026-06-16T12:00:00Z
---

## Implementation

Added a Dolphin KFileMetaData extractor under `integrations/dolphin/` that exposes
**Status**, **Assignee**, **Priority**, and **Labels** for ticketry entity files
(`*.task.md`, `*.milestone.md`, `*.doc.md`, `*.decision.md`).

### Components

- **`integrations/dolphin/ticketryextractor.cpp`** + **`.h`** + **`.json`** —
  KF6 `ExtractorPlugin` that invokes `ticketry-meta-cli` and registers four
  metadata properties (`Subject`, `Author`, `Description`, `Keywords`).
- **`integrations/dolphin/ticketry_meta_properties.py`** — testable helpers
  (filename detection, CLI resolution, JSON → property mapping).
- **`integrations/dolphin/CMakeLists.txt`** + **`install.sh`** + **`README.md`** —
  build/install steps for the KFileMetaData plugin module.

### Tests

- Rust: `cargo test -p ticketry-meta-cli` (column mapping + CLI contract).
- Python: `python3 -m unittest discover -s integrations/dolphin/tests` (9 tests;
  no KDE install required).

### Install (summary)

```bash
cargo install --path crates/ticketry-meta-cli
cd integrations/dolphin && cmake -B build -DCMAKE_INSTALL_PREFIX=$HOME/.local && cmake --build build
bash integrations/dolphin/install.sh
```

Restart Dolphin so the extractor is loaded. See README for KFileMetaData property
→ Dolphin label mapping.