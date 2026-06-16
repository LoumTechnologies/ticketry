---
id: bac39443-f5a6-4179-a18b-ceb7d2e9312b
slug: task-111
status: done
title: Add path column to ticketry list (-c path)
created_at: 2026-06-16T21:37:26.802685154Z
updated_at: 2026-06-16T21:37:26.802685154Z
---

## Summary

`ticketry list` supports custom columns via `-c`, but `path` is not a built-in
column. Passing `-c path,...` silently shows `-` for every row because
`resolve_cell` treats unknown names as YAML frontmatter fields — and `path` is
runtime context on `Ticket`, not frontmatter.

This matters when tickets live outside the default `work/` directory (e.g.
`catdb` with tickets under `docs/plans/`) and agents need to know which file to
open without running `ticketry show`.

## Example

```sh
ticketry list -c path,slug,status,title,blocked-by,branch next
```

Expected: a `PATH` column showing each ticket's file path relative to the repo
root (e.g. `work/task-45.task.md`).

## Implementation

In `crates/ticketry-cli/src/commands/list.rs`:

1. Add `"path"` arm to `resolve_cell` — display `t.path` stripped to a path
   relative to `repo_root` (same pattern as `foreign_branch_label`).
2. Add `"path" => "PATH"` to `column_header`.
3. Optionally cap width in `max_column_width` (paths can be long).
4. Unit test in the existing `resolve_cell` test module.

## Acceptance criteria

- [ ] `ticketry list -c path,slug` shows relative file paths
- [ ] Works on `list`, `list next`, and `list blocked`
- [ ] Unit test covers the `path` column
- [ ] `docs/getting-started.md` mentions `path` in the custom-columns example