---
id: 38f7d9ce-4877-45ab-9c63-410af3664b9c
slug: task-48
status: done
title: 'Windows Explorer IPropertyStore shell extension: status, assignee, priority, labels for .task.md files'
relations:
  contains:
  - b6f14ee8-15f7-4f27-ad87-786b1e2aab20
depends_on:
- 37bc7ecd-e1eb-437a-a022-26f92c82eaef
created_at: 2026-05-21T11:16:47.334617882Z
updated_at: 2026-06-16T12:00:00Z
---

## Implementation

Added a Windows Explorer `IPropertyStore` shell extension under
`integrations/windows-explorer/` that exposes **Status**, **Assignee**,
**Priority**, and **Labels** for ticketry entity files (`*.task.md`,
`*.milestone.md`, `*.doc.md`, `*.decision.md`).

### Components

- **`integrations/windows-explorer/src/PropertyHandler.cpp`** + headers —
  COM property handler implementing `IPropertyStore`, `IInitializeWithFile`, and
  `IInitializeWithStream`; invokes `ticketry-meta-cli` and registers four
  Windows Shell properties (`System.Subject`, `System.Author`, `System.Comment`,
  `System.Keywords`).
- **`integrations/windows-explorer/ticketry_meta_properties.py`** — testable
  helpers (filename detection, CLI resolution, JSON → property mapping).
- **`integrations/windows-explorer/CMakeLists.txt`** + **`install.ps1`** +
  **`README.md`** — MSVC/CMake build and `regsvr32` install steps.

### Tests

- Rust: `cargo test -p ticketry-meta-cli` (column mapping + CLI contract).
- Python: `python3 -m unittest discover -s integrations/windows-explorer/tests`
  (9 tests; no Windows install required).

### Install (summary)

```powershell
cargo install --path crates/ticketry-meta-cli
cd integrations/windows-explorer; cmake -B build -A x64; cmake --build build --config Release
powershell -ExecutionPolicy Bypass -File integrations/windows-explorer/install.ps1
```

Restart Explorer so the handler is loaded. See README for Windows property →
Explorer Details column mapping.