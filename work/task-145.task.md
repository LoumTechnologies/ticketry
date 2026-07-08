---
id: ccc29eef-a781-4d4b-8f4d-e48589f804f0
slug: task-145
status: todo
title: MCP set_status/get_status/delete_ticket are UUID-only (get_or_import), failing slugs with a misleading error
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.766773Z
updated_at: 2026-07-08T19:22:01.581305Z
preferred-model: sonnet
---

**Severity: medium-high. Verdict: CONFIRMED (reproduced).**

`get_or_import` has no slug fallback (unlike MCP `get_ticket` and CLI
`resolve_ticket`), so `set_status {"id":"task-1"}` on an existing ticket
returns "Ticket '[task-1](../work/done/task-1.task.md)' not found on any branch" (the slug is fed into
`import_ticket_from_branch`) while `get_ticket {"id":"task-1"}` on the same
server resolves fine.

**Where:** `crates/ticketry-mcp/src/handlers/mod.rs:37`.
