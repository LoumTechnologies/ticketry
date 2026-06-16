---
id: f728e34f-f65a-43bc-9729-2bc61fe7096d
slug: task-116
status: in-progress
title: Add path and full_path fields to MCP get_ticket response
depends_on:
- b4e9a60e-b0ac-40b3-a947-2994541e90c5
created_at: 2026-06-16T22:41:41.437918853Z
updated_at: 2026-06-16T22:41:41.437918853Z
---

## Summary

MCP `get_ticket` serializes the full `Ticket` struct. The `path` field is the absolute
filesystem path (`Ticket.path`), which conflicts with list/MCP-summary semantics where `path`
means repo-relative ([task-114](task-114.task.md)).

Add explicit `path` (relative) and `full_path` (absolute) fields without removing the existing
serde `path` field yet — avoid a silent breaking change.

## Implementation

In `crates/ticketry-mcp/src/handlers/get_ticket.rs`, after `serde_json::to_value(&t)`:

1. Set `full_path` from `t.path` (absolute, lossy string)
2. Set `path` to repo-relative via shared helper from [task-113](task-113.task.md)
3. Keep the original serde `path` key as-is for now (document as deprecated alias for
   `full_path` in [task-118](task-118.task.md))

Handle ambiguous/not-found responses — only enrich the successful full-ticket branch.

Update `get_ticket_by_uuid_returns_full_ticket` test in `dispatch/tests.rs`.

## Acceptance criteria

- [ ] `get_ticket` response includes `path` (repo-relative) and `full_path` (absolute)
- [ ] Existing serde `path` field still present (backward compatible)
- [ ] Dispatch test asserts both new fields