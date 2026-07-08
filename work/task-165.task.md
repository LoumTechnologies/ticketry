---
id: ed35217f-675b-44e7-bac9-a867d65b49ec
slug: task-165
status: todo
title: run_list/run_next/run_blocked are three near-identical ~80-line bodies
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.890288Z
updated_at: 2026-07-08T19:21:07.007992Z
preferred-model: opus
---

**Severity: cleanup/maintainability. Finder: simplification.**

open_db, resolve_milestone, filter validation, retain_live_branch_tickets,
dedup, --json, empty message, default columns, build_table, and the footer/
legend block are triplicated (the footer differs by one word). The [task-128](../work/task-128.task.md)
milestone fix and the branch-liveness filter each had to be applied three
times; the next fix can miss one with no test catching the divergence.
Parameterize by query closure + noun + default columns.

**Where:** `crates/ticketry-cli/src/commands/list.rs:289`.
