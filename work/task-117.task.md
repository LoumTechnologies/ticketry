---
id: addce55c-c24a-4251-b41d-840c9781b8c9
slug: task-117
status: todo
title: Normalize path field names in thread show (CLI and MCP)
depends_on:
- b4e9a60e-b0ac-40b3-a947-2994541e90c5
created_at: 2026-06-16T22:41:43.946302891Z
updated_at: 2026-06-16T22:41:43.946302891Z
---

## Summary

Thread surfaces use inconsistent labels for ticket file locations:

| Surface | Field | Value |
|---|---|---|
| `ticketry thread show` | `file:` | absolute |
| MCP `thread_show` | `file_path` | absolute |
| `ticketry show --plain` | `file:` | absolute |
| `list -c path` | `path` | relative |
| `list -c full_path` | `full_path` | absolute |

Align thread show with the `path` / `full_path` pair from [task-113](task-113.task.md).

## Implementation

**CLI** (`crates/ticketry-cli/src/commands/thread.rs`):

- Add `path:` (repo-relative) alongside existing `file:` (absolute) in `--plain` output
- In colored output, consider a `Path:` row (relative) next to `File:` (absolute)

**MCP** (`crates/ticketry-mcp/src/handlers/thread.rs`):

- Add `"path"` (relative) and `"full_path"` (absolute) to `thread_show` response
- Keep `"file_path"` for backward compatibility (same value as `full_path`)

Update `docs/thread.md` exedocs regex if output format changes.

## Acceptance criteria

- [ ] CLI `thread show` exposes both relative and absolute paths
- [ ] MCP `thread_show` includes `path` and `full_path`
- [ ] `file_path` retained in MCP response (no breaking change)
- [ ] `docs/thread.md` updated if cram output changes