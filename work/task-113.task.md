---
id: b4e9a60e-b0ac-40b3-a947-2994541e90c5
slug: task-113
status: todo
title: Extract shared ticket path helpers to ticketry-core
created_at: 2026-06-16T22:41:27.862353261Z
updated_at: 2026-06-16T22:41:27.862353261Z
---

## Summary

[task-111](task-111.task.md) and [task-112](task-112.task.md) added `path` (repo-relative) and
`full_path` (absolute) as list columns. The relative-path logic (`strip_prefix(repo_root)`) is
duplicated in `list.rs`, `thread.rs`, and MCP `handlers/thread.rs`.

Extract shared helpers to `ticketry-core` so every surface computes paths the same way.

## Canonical model

- `Ticket.path` is always **absolute** (from `scan_repo` / filesystem).
- **Repo-relative** display is a transform: `path.strip_prefix(repo_root)`.

## Implementation

Add a small module (e.g. `ticketry_core::ticket_path`):

1. `relative(repo_root, ticket_path) -> String` — repo-relative path, `"?"` on failure
   (match current `relative_ticket_path` behavior in `list.rs`).
2. `absolute(ticket_path) -> String` — `to_string_lossy()` wrapper for display.

Refactor callers:

- `crates/ticketry-cli/src/commands/list.rs` — use shared helper, remove local fn
- `crates/ticketry-cli/src/commands/thread.rs` — replace inline `strip_prefix`
- `crates/ticketry-mcp/src/handlers/thread.rs` — replace `ticket_rel_path` duplication

## Acceptance criteria

- [ ] Shared helpers live in `ticketry-core` with unit tests
- [ ] `list.rs`, CLI `thread.rs`, and MCP `thread.rs` use the shared helpers
- [ ] No behavior change to existing `list -c path` / `full_path` output