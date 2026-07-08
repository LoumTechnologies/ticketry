---
id: b06c6198-f944-4802-bdcf-d22f8fc1d1e8
slug: task-162
status: todo
title: 'DB query waste: per-ticket relations SELECT (N+1) and get_ticket hydrating every ticket on every branch'
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.867636Z
updated_at: 2026-07-08T19:22:57.350096Z
preferred-model: sonnet
---

**Severity: perf. Verdict: high-confidence (finder-verified).**

(1) `load_relations_into` prepares and executes one SELECT per ticket inside
every `query_tickets` call — listing 500 tickets is 500 per-row queries, and
the health footer multiplies that by its 8+ scans. Replace with one
branch-wide grouped SELECT (or at least `prepare_cached`).
(2) `get_ticket` runs `query_tickets(&TicketFilter::default())` — hydrating
every ticket on every branch with all joins — then retains one id+branch
match. It's called in loops (`ticketry commits` per descendant), making
lookups O(N) each. Use WHERE id=? AND branch=?.

**Where:** `crates/ticketry-core/src/db/relations.rs:57`, `crates/ticketry-core/src/db/mod.rs:283`.
