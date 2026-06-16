---
id: c0c1481d-9cfc-4641-8458-0d2bc7d15da0
slug: task-115
status: todo
title: Add repo-relative path to ticketry show --plain
depends_on:
- b4e9a60e-b0ac-40b3-a947-2994541e90c5
created_at: 2026-06-16T22:41:38.774738225Z
updated_at: 2026-06-16T22:41:38.774738225Z
---

## Summary

`ticketry show --plain` emits `file: <absolute>` but no repo-relative path. `ticketry list -c
path,full_path` exposes both forms. Agents parsing `--plain` output should get the same pair
without running `list`.

Keep `file:` for backward compatibility; add `path:` for the repo-relative form (matching
list column semantics).

## Example

```
slug: task-112
status: done
...
path: work/task-112.task.md
file: /home/user/src/ticketry/work/task-112.task.md
```

## Implementation

In `crates/ticketry-cli/src/commands/show.rs` (`--plain` branch):

1. Emit `path:` using shared helper from [task-113](task-113.task.md)
2. Keep existing `file:` line (absolute) unchanged

Optionally update the colored `File:` row to show both — only if it stays readable; otherwise
plain mode only.

Add/update CLI test in `crates/ticketry-cli/tests/` if one exists for `show --plain`.

## Acceptance criteria

- [ ] `ticketry show <id> --plain` includes `path:` (repo-relative) and `file:` (absolute)
- [ ] Existing `file:` line unchanged (no breaking change for parsers)
- [ ] Test covers the new `path:` line