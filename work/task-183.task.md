---
id: 968c3a6d-bd44-4e8c-85a8-6edf6eaf1f87
slug: task-183
status: todo
title: upsert_ticket runs ~8 statements across 7 tables with no transaction for direct callers
relations:
  contains:
  - 3a1d12f3-58ad-4d84-b875-9617057dde9b
created_at: 2026-07-10T01:39:17.481801Z
updated_at: 2026-07-10T03:15:45.092872Z
preferred-model: sonnet
---

**Severity: medium. Verdict: CONFIRMED (code path).**

Inside `reindex_branch` the SAVEPOINT covers it, but direct callers —
`status`/`edit`/`field` writes, MCP `set_status`, automations'
`apply_automation_effect`, web handlers — call `upsert_ticket` bare. An
interruption or mid-sequence error (e.g. lock contention) leaves partial
state: ticket row replaced but old labels/deps deleted and not
reinserted, or vice versa. Wrapping the method in its own savepoint also
batches the implicit per-statement transactions (faster).

Related: [task-143](task-143.task.md) (index clear-before-read) — same
theme, different code path.

**Where:** `crates/ticketry-core/src/db/mod.rs:60-186`.
