---
id: 44984fc8-ea77-4f00-9899-6d0667c409de
slug: task-142
status: todo
title: 'Web POST /api/tickets: slug race — concurrent creates get same slug, second silently overwrites first'
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.751222Z
updated_at: 2026-07-08T19:21:38.062105Z
preferred-model: sonnet
---

**Severity: high (data destruction). Verdict: CONFIRMED (code-level).**

The handler computes `config.next_slug` under the state mutex but releases
it before the file write and DB upsert. Two concurrent creates both get e.g.
`task-43`, both `std::fs::write` the same path (no create_new/exists check);
the first ticket is destroyed yet both callers receive 201 Created with
distinct UUIDs, one pointing at a nonexistent ticket.

**Fix sketch:** hold the lock across slug allocation + write, or use
`File::create_new` and retry on collision.

**Where:** `crates/ticketry-web/src/lib.rs:168`.
