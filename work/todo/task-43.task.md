---
id: e4aa4691-8421-4440-a675-aa24ad3e8e77
slug: task-43
status: done
title: 'Nautilus (GNOME) column provider plugin: status, assignee, priority, labels columns for .task.md files'
relations:
  contains:
  - b6f14ee8-15f7-4f27-ad87-786b1e2aab20
depends_on:
- 37bc7ecd-e1eb-437a-a022-26f92c82eaef
created_at: 2026-05-21T11:16:35.400454351Z
updated_at: 2026-06-16T12:00:00Z
---

## Implementation

Added a Nautilus column provider under `integrations/nautilus/` that registers
**Status**, **Assignee**, **Priority**, and **Labels** columns for ticketry
entity files (`*.task.md`, `*.milestone.md`, `*.doc.md`, `*.decision.md`).

### Components

- **`integrations/nautilus/ticketry-columns.py`** — Nautilus `ColumnProvider` +
  `InfoProvider` extension; caches per-path results.
- **`integrations/nautilus/ticketry_meta_columns.py`** — testable helpers (filename
  detection, CLI resolution, JSON → column attribute mapping).
- **`crates/ticketry-meta-cli/`** — Rust helper binary using `ticketry-meta` to
  print `{"status","assignee","priority","labels"}` JSON for a file path.
- **`integrations/nautilus/install.sh`** + **`README.md`** — user install steps,
  Nautilus 3.x vs 4.x / `nautilus-python` compatibility notes.

### Tests

- Rust: `cargo test -p ticketry-meta-cli` (column mapping + CLI contract).
- Python: `python3 -m unittest discover -s integrations/nautilus/tests` (7 tests;
  no Nautilus install required).

### Install (summary)

```bash
cargo install --path crates/ticketry-meta-cli
bash integrations/nautilus/install.sh
nautilus -q
```

Enable columns via right-click on the list-view header in Nautilus.