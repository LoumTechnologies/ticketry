---
id: 5c54199d-4098-4de1-99de-e31738cdc76c
slug: task-188
status: todo
title: 'Web UI: port 7890 hardcoded (no flag/env), start_background swallows bind errors'
relations:
  contains:
  - 3a1d12f3-58ad-4d84-b875-9617057dde9b
created_at: 2026-07-10T01:39:17.496796Z
updated_at: 2026-07-10T03:15:48.853713Z
preferred-model: haiku
---

**Severity: low-medium. Verdict: CONFIRMED (code inspection).**

1. `pub const PORT: u16 = 7890` with no `--port` flag or env override —
   a port conflict makes `ticketry ui` unusable with no recourse, and
   two repos cannot serve UIs simultaneously.
2. `start_background` spawns a thread and discards the serve result: if
   the port is taken (e.g. a second instance), the UI silently does not
   exist while the caller believes it is running.

**Fix sketch:** `--port`/`TICKETRY_UI_PORT` (default 7890), and log the
bind error (or try the next port) in `start_background`.

**Where:** `crates/ticketry-web/src/lib.rs:286,301-310`.
