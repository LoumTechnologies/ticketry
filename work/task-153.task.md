---
id: f5642405-21e0-4d75-b649-3d203f4706e2
slug: task-153
status: todo
title: -f key=value silently never matches numeric/boolean custom fields (TEXT vs json_extract native type)
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.809921Z
updated_at: 2026-07-08T19:22:32.756540Z
preferred-model: sonnet
---

**Severity: medium-high (violates the 'loud filters' guarantee). Verdict: CONFIRMED (SQLite semantics verified).**

`FieldFilter::to_sql` emits `json_extract(t.extra_json,'$.key') = ?` binding
TEXT, but YAML `effort: 3` is stored as a JSON number, and in SQLite
`json_extract('{"effort":3}','$.effort') = '3'` is 0 (INTEGER vs TEXT).
Only Lt/Le/Gt/Ge cast to REAL. So `ticketry list -f effort=3` (or
`-f reviewed=true`) silently returns nothing — the key passes CLI validation
so no error is raised. No numeric equality-filter test exists.

**Where:** `crates/ticketry-core/src/db/filter.rs:94-101`, storage via `crates/ticketry-core/src/db/mod.rs:64`.
