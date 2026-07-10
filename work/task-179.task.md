---
id: d0cc84fd-fd75-4b9f-98d0-20ab1389ad14
slug: task-179
status: todo
title: find_cycle_ids_and_affected derives ancestry from dots in the UUID id — descendant expansion is dead code
relations:
  contains:
  - 3a1d12f3-58ad-4d84-b875-9617057dde9b
created_at: 2026-07-10T01:39:17.470649Z
updated_at: 2026-07-10T03:15:42.565023Z
preferred-model: sonnet
---

**Severity: low-medium (silent feature loss). Verdict: CONFIRMED.**

`ancestor_ids` parses hierarchy from dots in the ticket **id**
(`task-1.2.3` convention), but ids have been UUIDs since [milestone-10](../work/milestone-10.task.md) —
`rfind('.')` never matches, so "descendants of a ticket in a cycle" are
never flagged. Only directly-cyclic tickets are reported.

**Fix:** walk `parent_id` from the DB (or match on slug, which still
carries the dot convention for children).

**Where:** `crates/ticketry-core/src/db/cycles.rs:39,108-117`.
