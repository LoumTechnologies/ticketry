---
id: 2290bf40-189d-4ca9-872e-ce3ebfa079ab
slug: task-177
status: todo
title: Interactive edit evaluates workflow rules against pre-edit fields — blocks edits that satisfy the rule in the same pass
relations:
  contains:
  - 3a1d12f3-58ad-4d84-b875-9617057dde9b
created_at: 2026-07-10T01:39:17.464733Z
updated_at: 2026-07-10T03:15:41.670950Z
preferred-model: haiku
---

**Severity: medium. Verdict: CONFIRMED (code path).**

The interactive `$EDITOR` loop calls
`check_violations(&ticket, change, &config)` with the **pre-edit**
ticket, so a single edit that both sets a required field (e.g.
`reviewed: true`) and transitions status to `done` is wrongly blocked:
the rule sees the old fields. The non-interactive path in the same file
validates `updated`. CLI `status` is unaffected (fields don't change
there).

**Fix:** pass `&updated` to `check_violations` in the interactive loop.

Related: [task-166](task-166.task.md) (guard unification) — this is a
concrete divergence a unified core guard would have prevented.

**Where:** `crates/ticketry-cli/src/commands/edit.rs:181`.
