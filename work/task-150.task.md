---
id: e6fefd00-af68-40bc-8dbe-368a9c4d6d7a
slug: task-150
status: todo
title: CRLF ticket files fail to parse ('Missing YAML frontmatter') and can abort the whole branch reindex
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.794821Z
updated_at: 2026-07-08T19:22:09.306668Z
preferred-model: sonnet
---

**Severity: medium-high. Verdict: CONFIRMED.**

`split_frontmatter` requires `starts_with("---\n")` and closes on
`"\n---\n"`; no CRLF normalization exists anywhere in the repo. A CRLF file
(Windows editor, core.autocrlf) gets a misleading error even though it
visibly starts with `---`, and silently drops out of the index
(`reindex.rs:44` discards parse errors). Worse: the pre-pass
`upgrade_slug_id_to_uuid(path)?` at `reindex.rs:35` propagates the parse
error and aborts the entire branch reindex.

**Where:** `crates/ticketry-core/src/parser.rs:228-241`, `crates/ticketry-core/src/db/reindex.rs:35,44`.
