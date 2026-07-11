---
id: 42159f94-76b1-4cc6-a4b2-ec789eae0c37
slug: task-186
status: done
title: 'Query layer silently degrades corrupt data: filter_map drops rows, unparseable timestamps become now()'
relations:
  contains:
  - 3a1d12f3-58ad-4d84-b875-9617057dde9b
created_at: 2026-07-10T01:39:17.490326Z
updated_at: 2026-07-10T03:15:47.385549Z
preferred-model: opus
---

**Severity: low-medium (masks corruption). Verdict: CONFIRMED (code paths).**

Several read paths hide data problems instead of surfacing them:

- `.filter_map(|r| r.ok())` in enrich_ticket, get_slugs_matching,
  get_dependents, relations queries, etc. silently drops rows that fail
  to decode.
- `created_at`/`updated_at` that fail RFC-3339 parsing silently become
  `Utc::now()` — corrupt data reads as "just updated" and sorts to the
  top of `-S updated_at`.
- `do_reindex` skips tickets that fail to parse with no count in the
  command output (health checks catch some cases later).

**Fix sketch:** propagate row errors (they are already `Result`),
fall back to epoch + a warning for bad timestamps, and report a
"skipped N unparseable files" line from reindex.

Related: [task-150](task-150.task.md) (CRLF parse abort),
[task-139](task-139.task.md) (silent depends_on deletion).

**Where:** `crates/ticketry-core/src/db/query.rs:127-132,428-433`,
`crates/ticketry-core/src/db/mod.rs:296-331`,
`crates/ticketry-core/src/db/reindex.rs:44`.
