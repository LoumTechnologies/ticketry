---
id: 919f6466-49c6-4333-af10-14e2dfc9b93d
slug: task-144
status: todo
title: '`ticketry new --parent <slug>` always fails — UUID-only lookup contradicts the slugs-or-UUIDs contract'
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.761549Z
updated_at: 2026-07-08T19:21:53.705079Z
preferred-model: sonnet
---

**Severity: high (documented feature broken). Verdict: CONFIRMED (reproduced).**

`new --parent` uses UUID-only `db.get_ticket` instead of `resolve_ticket`,
so `ticketry new "child" --parent task-1` exits 1 with "Parent ticket
'[task-1](../work/done/task-1.task.md)' not found" even though [task-1](../work/done/task-1.task.md) exists — contradicting
docs/getting-started.md line 82 and the "IDs or slugs, use either" contract.
MCP create_ticket's parent path (`next_child_id`) has the same defect.

**Where:** `crates/ticketry-cli/src/commands/new.rs:117`.
