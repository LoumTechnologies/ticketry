---
id: 22dee536-6fb3-42bd-9180-cc9096478c07
slug: task-164
status: todo
title: 'field.rs: five copy-pasted mutation pipelines + hand-maintained deny-list — replace with a field registry'
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.882071Z
updated_at: 2026-07-08T19:20:59.437425Z
preferred-model: opus
---

**Severity: cleanup/maintainability. Finder: simplification + altitude.**

`run_priority`, `run_assignee`, `run_labels`, `run_parent`, and the
custom-field path are five ~110-line copies of the same
unset/get/set skeleton (clone-before, schema guard, workflow guard,
updated_at, persist, fire_after_changes, print). A generic driver with
per-field get/set/unset closures collapses ~450 lines. The
`canonical_field_guidance` deny-list drifts the same way: a new typed
frontmatter field absent from both match lists gets silently stashed in
`extra`, writing a shadowed YAML key that fights the typed field.

**Where:** `crates/ticketry-cli/src/commands/field.rs:39-553`.
