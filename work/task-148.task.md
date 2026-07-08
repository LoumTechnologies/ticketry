---
id: ae96de5c-15e5-4eaf-aa78-2ae46f9e4ade
slug: task-148
status: todo
title: thread show panics (or misattributes) when the ticket body has uncommitted edits
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.784675Z
updated_at: 2026-07-08T19:20:12.556651Z
preferred-model: opus
---

**Severity: high (panic). Verdict: CONFIRMED (panic reproduced).**

`word_level_blame` computes span byte offsets from committed versions only,
but both CLI and MCP callers apply them to the working-tree body
(`ticket.description`). With uncommitted edits the offsets are stale:
reproduced panic "start byte index 6 is not a char boundary" at
`thread.rs:407` via unchecked slice after inserting multibyte chars; with
ASCII-only edits it silently attributes the wrong text.

**Where:** `crates/ticketry-core/src/thread.rs:139-206,407`, callers `crates/ticketry-cli/src/commands/thread.rs:47`, `crates/ticketry-mcp/src/handlers/thread.rs:22`.
