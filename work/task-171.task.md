---
id: 42e146e0-bc1f-4f12-81e4-d66b3a38d5ad
slug: task-171
status: todo
title: commits.rs re-implements detect_main_branch and has_non_main_ref from git.rs
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.926469Z
updated_at: 2026-07-08T19:24:17.885136Z
preferred-model: haiku
---

**Severity: cleanup. Finder: simplification.**

The main-branch auto-detect closure (master → main → current) and the
ref-filtering predicate duplicate private git.rs helpers used for the graph
"merged" coloring — the graph's colors and the CLI's branch labels can
compute different mainlines if one copy changes. Make `detect_main_branch`
pub and share one ref-filter helper.

**Where:** `crates/ticketry-cli/src/commands/commits.rs:69`, `crates/ticketry-core/src/git.rs` (detect_main_branch, has_non_main_ref).
