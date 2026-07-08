---
id: e6f1bf8d-4897-42a9-8c98-097b06b6a699
slug: task-141
status: todo
title: MCP set_status and web PATCH bypass workflow-rule guard that CLI status enforces
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.745656Z
updated_at: 2026-07-08T19:19:57.018145Z
preferred-model: opus
---

**Severity: high. Verdict: CONFIRMED (reproduced).**

Error-severity `[[workflow.rules]]` transitions are blocked by CLI `status`
but written to disk by MCP `set_status` (only a post-hoc
`_CONSISTENCY_WARNINGS` note) and by web `PATCH /api/tickets/:id/status`
(only `is_valid_status`). The three surfaces disagree about the lifecycle,
and automations fire inconsistently too.

**Right altitude fix:** one core `apply_status_transition` (validate rules +
write + reindex + fire automations) used by CLI, MCP, and web.

**Where:** `crates/ticketry-mcp/src/handlers/set_status.rs:24`, `crates/ticketry-web/src/lib.rs:225`.
