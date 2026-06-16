---
id: ce37a60e-4970-490f-8c8f-1ecc76679b93
slug: task-112
status: todo
title: Add full_path column to ticketry list (-c full_path)
created_at: 2026-06-16T22:21:53.375395603Z
updated_at: 2026-06-16T22:21:53.375395603Z
---

## Summary

`ticketry list -c path` ([task-111](../work/task-111.task.md)) shows each ticket's file path relative to
the repo root. Sometimes agents need the absolute filesystem path — e.g. when
opening files across worktrees, passing paths to external tools, or when the
repo root is not the current working directory.

Add a `full_path` built-in column that displays `Ticket.path` as an absolute
path (no `strip_prefix`).

## Example

```sh
ticketry list -c full_path,path,slug next
```

Expected:

```
FULL PATH                                          PATH                    SLUG
/home/user/src/catdb/docs/plans/task-49.task.md    docs/plans/task-49...   task-49
```

## Implementation

In `crates/ticketry-cli/src/commands/list.rs` (same pattern as [task-111](../work/task-111.task.md) `path`):

1. Add `"full_path"` arm to `resolve_cell` — display `t.path` via
   `.display()` (or `to_string_lossy()` for non-UTF8).
2. Add `"full_path" => "FULL PATH"` to `column_header`.
3. Cap width in `max_column_width` (absolute paths are long; e.g. 64).
4. Unit test in the existing `resolve_cell` test module.
5. Ensure parent-flag inheritance for `next`/`blocked` already covers this
   (no extra work unless a regression is found).

## Acceptance criteria

- [ ] `ticketry list -c full_path,slug` shows absolute file paths
- [ ] Works on `list`, `list next`, and `list blocked`
- [ ] Unit test covers the `full_path` column
- [ ] `docs/getting-started.md` mentions `full_path` alongside `path`