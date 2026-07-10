---
id: ebb22596-2014-4ed9-bf9c-7c21e9e6a7fe
slug: task-154
status: todo
title: Terminal statuses and -S sort keys interpolated into SQL unescaped (won't-fix breaks list next/blocked; ORDER BY injection)
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.815799Z
updated_at: 2026-07-10T01:40:49.483633Z
preferred-model: opus
---


**Severity: medium-high. Verdict: CONFIRMED.**

`format!("'{}'", terminals.join("','"))` splices raw config strings into
`NOT IN (...)` — a terminal status like `won't-fix` yields a prepare error
in `list next`/`list blocked`. `SortSpec::to_order_sql` interpolates the raw
`-S` key into `json_extract`/ORDER BY with no validation (unlike `-f`, which
`validate_field_filters` gates), allowing arbitrary expression injection.

**Fix sketch:** bind statuses as parameters; validate sort keys like field
filters (or quote identifiers).

**Where:** `crates/ticketry-core/src/db/query.rs:289,305-310,355,371-378`, `crates/ticketry-core/src/db/filter.rs:127-137`, `crates/ticketry-cli/src/commands/list.rs:210,300,382`.

**Addendum (2026-07-09 review):** `FieldFilter::to_sql` has the same shape for
`-f` keys: the key is interpolated into `json_extract(t.extra_json, '$.{key}')`
unescaped (`crates/ticketry-core/src/db/filter.rs:91`). `validate_field_filters`
only accepts keys that exist in some ticket's `extra`, but frontmatter keys are
arbitrary user strings — a key containing `')` passes validation and breaks out
of the JSON-path literal. Fix alongside the sort-key handling (quote/escape the
JSON path, or bind it via `json_extract(t.extra_json, ?)`).
