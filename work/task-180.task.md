---
id: e268d23b-be49-4542-8e4e-49ad6524aeba
slug: task-180
status: todo
title: GROUP_CONCAT comma-splitting corrupts labels (and any relation id) containing commas
relations:
  contains:
  - 3a1d12f3-58ad-4d84-b875-9617057dde9b
created_at: 2026-07-10T01:39:17.473463Z
updated_at: 2026-07-10T03:15:43.405174Z
preferred-model: sonnet
---

**Severity: medium. Verdict: CONFIRMED (code path).**

`query_tickets`/`query_tickets_raw` fold labels, milestone ids, and
depends_on ids with `GROUP_CONCAT` and re-split on `','`. A label like
`needs review, urgent` round-trips as two labels in every list/show
and gets re-indexed split on the next upsert. UUIDs are safe today, but
labels are arbitrary user strings.

**Fix sketch:** `GROUP_CONCAT(x, char(31))` and split on the unit
separator, or load labels/deps with the same grouped-select approach
planned for relations in [task-162](task-162.task.md).

**Where:** `crates/ticketry-core/src/db/query.rs:97-99,151-161,451-460`.
