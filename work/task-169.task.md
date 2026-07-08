---
id: c81c5e93-f828-486e-9f8d-e41abcd7c329
slug: task-169
status: todo
title: '{id, slug, path, full_path} JSON object hand-built at every emission site — MCP create_ticket has already drifted'
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.913595Z
updated_at: 2026-07-08T19:23:21.100035Z
preferred-model: sonnet
---

**Severity: cleanup with a live contract violation. Finder: altitude.**

The canonical ticket-ref shape is built by hand in new.rs, edit.rs,
milestone.rs, plan.rs, and MCP create_ticket — which already violates the
documented convention: it returns the absolute path under `"path"` and
omits `full_path` entirely. One shared serializer ends the drift.

**Where:** `crates/ticketry-mcp/src/handlers/create_ticket.rs:131`, `crates/ticketry-cli/src/commands/new.rs:257`, `edit.rs:271`, `milestone.rs:96`, `plan.rs:279`.
