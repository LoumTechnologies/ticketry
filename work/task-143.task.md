---
id: b72d8159-8aff-4f87-a49f-6b2a7b09fe27
slug: task-143
status: todo
title: '`ticketry index` clears a branch before reading it, with no transaction — errors wipe the branch from the index'
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.756176Z
updated_at: 2026-07-08T19:21:45.683730Z
preferred-model: sonnet
---

**Severity: high. Verdict: CONFIRMED.**

`sync.rs` calls `db.clear_branch(branch)?` before either read path, and both
error paths `continue` after the clear — a transient git error leaves the
branch wiped from every query until a future successful index. No
SAVEPOINT/transaction anywhere in sync.rs (`clear_branch` is bare autocommit
DELETEs), so a mid-loop "database is locked" from the background git-hook
reindexer aborts with the branch half-indexed. `reindex_branch`
(`db/reindex.rs:17-26`) wraps the identical sequence in `SAVEPOINT reindex`
precisely to avoid this; sync.rs never got the same treatment.

**Where:** `crates/ticketry-cli/src/commands/sync.rs:38-77`, `crates/ticketry-core/src/db/mod.rs:215-234`.
