---
id: 1640fabe-b0a5-489f-98b6-9ed905ee1d62
slug: task-114
status: todo
title: Add path and full_path to MCP ticket_summary
depends_on:
- b4e9a60e-b0ac-40b3-a947-2994541e90c5
created_at: 2026-06-16T22:41:36.133738225Z
updated_at: 2026-06-16T22:41:36.133738225Z
---

## Summary

MCP `list_tickets`, `board`, and `list_milestones` all use `ticket_summary`, which omits file
paths entirely. Agents must call `get_ticket` per row to learn where a ticket lives — the exact
gap [task-112](task-112.task.md) solved for the CLI with `list -c full_path,path`.

Add both path fields to summaries so bulk MCP queries are self-contained.

## Implementation

In `crates/ticketry-mcp/src/tools.rs` (`ticket_summary`):

- `"path"`: repo-relative (via shared helper from [task-113](task-113.task.md))
- `"full_path"`: absolute (`Ticket.path`)

`ticket_summary` needs `repo_root` — thread it from each handler (`list_tickets`, `board`,
`list_milestones`).

Update `crates/ticketry-mcp/src/dispatch/tests.rs` with assertions on the new fields.

## Acceptance criteria

- [ ] `list_tickets`, `board`, and `list_milestones` responses include `path` and `full_path`
- [ ] `path` is repo-relative; `full_path` is absolute
- [ ] MCP dispatch tests cover the new fields