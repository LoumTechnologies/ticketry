---
id: af8bb25a-d00d-4ad2-b7e9-ed7e30357b76
slug: task-190
status: todo
title: 'Minor cleanups: clippy println! warnings, mem::take no-op, duplicated row-mapping closure in db/query.rs'
relations:
  contains:
  - 3a1d12f3-58ad-4d84-b875-9617057dde9b
created_at: 2026-07-10T01:39:17.502797Z
updated_at: 2026-07-10T03:15:49.991157Z
preferred-model: sonnet
---

**Severity: cleanup.**

- `cargo clippy --workspace --all-targets`: 4 "redundant reference in
  `println!` argument" warnings in ticketry-cli — auto-fixable with
  `cargo clippy --fix`.
- `crates/ticketry-core/src/thread.rs:467-469`:
  `std::mem::take(&mut current_author.clone())` (and two siblings) is a
  no-op wrapper around `.clone()`.
- `crates/ticketry-core/src/db/query.rs`: `query_tickets_raw` duplicates
  the entire ~40-line row→Ticket mapping closure from `query_tickets` —
  extract a shared `row_to_ticket` (the column-layout regression test in
  db/mod.rs exists precisely because these can drift).
