---
id: 430613ea-22ed-451b-a05b-f96deffb74f6
slug: task-155
status: todo
title: 'Built-in auto-close cascade never completes: milestone auto-close evaluates against pre-effect DB state'
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.822946Z
updated_at: 2026-07-08T19:20:35.947574Z
preferred-model: opus
---

**Severity: medium-high. Verdict: CONFIRMED.**

`run_automations_after_mutation` is fire-then-apply with no fixpoint:
cascade targets are resolved before any effect lands, and
`collect_milestones_to_auto_close` reads the intermediate ticket's
not-yet-updated DB status (the code even comments "it might not have been
applied yet"). Milestone M containing only parent P (children A done, B just
set done): P auto-closes, but M's check sees P still open → M stays open
forever; no later mechanism closes it without another explicit mutation.
The doc comment promises exactly this chain (`mod.rs:24-25`). The existing
multi-level test uses generic Target::Parent, not the built-in codes.

**Where:** `crates/ticketry-core/src/workflow/automations/mod.rs:287,352,451-461`, `crates/ticketry-core/src/db/rollup.rs:100-166`.
