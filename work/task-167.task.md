---
id: 2d514272-26bb-4bf0-b9e7-ef89130cc381
slug: task-167
status: todo
title: Milestone slug-or-UUID resolution copy-pasted three times with diverging strictness and error text
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.902615Z
updated_at: 2026-07-08T19:23:05.115277Z
preferred-model: sonnet
---

**Severity: cleanup. Finder: reuse.**

The [task-127](../work/task-127.task.md) resolution loop in MCP create_ticket is copied verbatim from
CLI new.rs; list.rs has a third strict variant; MCP
`resolve_milestone_optional` still silently passes unknown refs through —
the exact bug [task-128](../work/task-128.task.md) fixed only in the CLI copy. Wrap
`db.resolve_milestone_slug` once in ticketry-core and call it everywhere.

**Where:** `crates/ticketry-mcp/src/handlers/create_ticket.rs:77`, `crates/ticketry-cli/src/commands/new.rs:154-165`, `crates/ticketry-cli/src/commands/list.rs:623`, `crates/ticketry-core/src/db/query.rs:481`.
