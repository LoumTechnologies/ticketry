---
id: eb547356-4fdd-4c20-b66f-f7d196078565
slug: task-152
status: todo
title: Stale-link fixer compares basenames only — directory moves are never detected
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.805056Z
updated_at: 2026-07-08T19:22:24.775080Z
preferred-model: sonnet
---

**Severity: medium. Verdict: CONFIRMED.**

`maybe_fix_stale_link` returns "not stale" whenever the link URL's basename
matches the indexed path's basename. Moving `work/task-42.task.md` →
`archive/task-42.task.md` preserves the basename, so the now-dead `work/`
link is left in place. The UUID branch has the same basename-only comparison.
Existing test only covers a basename change.

**Where:** `crates/ticketry-core/src/reference/normalize.rs:400-428`.
