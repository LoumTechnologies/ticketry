---
id: 7572b16e-7d41-4faa-be09-69527865574a
slug: task-178
status: todo
title: collect_parents_to_auto_close recurses on parent_id with no visited set — parent cycles stack-overflow on status done
relations:
  contains:
  - 3a1d12f3-58ad-4d84-b875-9617057dde9b
created_at: 2026-07-10T01:39:17.467674Z
updated_at: 2026-07-10T03:15:42.106486Z
preferred-model: sonnet
---

**Severity: medium. Verdict: CONFIRMED (code path).**

`collect_parents_to_auto_close` recurses upward via `parent_id` with no
cycle protection. `parent_id` is user-editable frontmatter, so two
tickets naming each other as parents (both terminal, or with all-done
children) recurse until stack overflow the next time any related ticket
is set `done` — via CLI, MCP, or automations. `get_descendant_ids`
already carries a visited set for the downward direction; the upward
walk needs the same.

Distinct from [task-155](task-155.task.md) (cascade evaluates pre-effect
DB state): that is a fixpoint/ordering bug, this is unbounded recursion.

**Where:** `crates/ticketry-core/src/db/rollup.rs:70-120`.
