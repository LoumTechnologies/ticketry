---
id: 7531190f-f779-4720-9974-df0f8de2e74a
slug: task-160
status: todo
title: Every command (including read-only list/show) runs a full clear+rescan+reparse of the branch index
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.856065Z
updated_at: 2026-07-08T19:20:43.588275Z
preferred-model: opus
---

**Severity: perf, high impact. Verdict: CONFIRMED.**

`open_db_inner` unconditionally calls `reindex_branch`, which has no
tip/mtime guard: clear_branch, scan_repo, then per file (1) a read+parse in
`upgrade_slug_id_to_uuid`, (2) parse+upsert, (3) possible re-parse+re-upsert
in depends_on normalization — 2-3 reads/parses per ticket per command
(~1000-1500 for 500 tickets) even when nothing changed. The incremental tip
cache is used only by `sync.rs`. Runs even under `--quiet`.

**Fix sketch:** reuse the tip cache + worktree mtime/dirty check in open_db.

**Where:** `crates/ticketry-cli/src/commands/mod.rs:122-124`, `crates/ticketry-core/src/db/reindex.rs:28-62`, `crates/ticketry-cli/src/commands/sync.rs:31`.
