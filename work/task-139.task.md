---
id: 54991317-8281-4930-847f-a0b6de30c62a
slug: task-139
status: todo
title: Reindex silently deletes unresolvable depends_on entries from git-tracked ticket files
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.735376Z
updated_at: 2026-07-08T19:19:41.329894Z
preferred-model: opus
---

**Severity: critical (silent data loss on every reindex). Verdict: CONFIRMED.**

`resolve_dependency_ids` drops any slug it cannot resolve (no else branch;
comment says "stale slug reference — silently drop"), and
`normalize_depends_on_in_frontmatter` rewrites the file whenever
`resolved != fm.depends_on` — there is no guard preserving unresolvable
entries. This runs in pass 2 of every `reindex_branch` (i.e. nearly every command).

**Failure scenario:** [task-5](../work/done/task-5.task.md) has `depends_on: [task-3]`; [task-3](../work/done/task-3.task.md)'s file has a
YAML error (pass-1 `if let Ok` at `db/reindex.rs:44` silently skips it) or
exists only on another branch (lookup is branch-scoped, `relations.rs:136`)
→ [task-5](../work/done/task-5.task.md)'s frontmatter is rewritten to disk without the dependency; the edge
is permanently lost and [task-5](../work/done/task-5.task.md) shows as unblocked in `list next`.

**Where:** `crates/ticketry-core/src/db/relations.rs:154-202`, `crates/ticketry-core/src/db/reindex.rs:44,52-53`.
