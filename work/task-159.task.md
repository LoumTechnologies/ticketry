---
id: 0946eb9c-4857-4379-ac81-404700e2b774
slug: task-159
status: todo
title: Non-TTY editor hang fixed only in `edit` — five other --edit call sites still block forever
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.849673Z
updated_at: 2026-07-08T19:22:48.516314Z
preferred-model: sonnet
---

**Severity: medium (recurrence of [task-137](../work/task-137.task.md)'s bug). Verdict: high-confidence (finder-verified).**

The [task-137](../work/task-137.task.md) fix lives in edit.rs's command body instead of the shared
`open_in_editor()` helper, which still spawns `$EDITOR` unconditionally.
`new --edit`, `decision new/update --edit`, and `doc new/update --edit`
all still hang when invoked without a terminal.

**Fix at the right altitude:** move the TTY check into `open_in_editor`.

**Where:** `crates/ticketry-cli/src/commands/new.rs:234`, `decision.rs:118,220`, `doc.rs:105,204`.
