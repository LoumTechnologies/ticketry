---
id: 9ca27cd1-dfaf-4ca2-9111-ddd58e244ac6
slug: task-122
status: todo
title: 'Machine-readable output: --json for new/list/show'
relations:
  contains:
  - dc58e10a-68a6-4e9f-b264-edf3e8b3a8db
created_at: 2026-06-23T13:33:41.908758Z
updated_at: 2026-06-23T13:33:41.908758Z
---


## Context

`ticketry new`/`list`/`show` print prose only — there is no `--json` /
`--porcelain`. Agents scrape the new slug with `grep -o 'task-[0-9]*'`. This
caused a real bug during a planning session: an INFO-level stderr log line
(`slug-or-uuid mismatch in depends_on … task-1 …`, emitted when `--depends-on`
is used) leaks the *dependency's* slug, so a `2>&1` capture matched the wrong
slug and corrupted the alias→slug mapping. (Note: the standing health warnings
already go to stderr — that part is fine; the gap is a clean machine channel.)

## Approach

- Add `--json` to `new`, `show`, and `list`.
  - `new --json` emits exactly `{"id","slug","path","full_path"}`.
  - `list --json` emits an array; `show --json` emits the full record.
- Demote the `slug-or-uuid mismatch in depends_on` line from INFO to debug, or
  suppress it under `--json`, so stderr stays quiet for scripted runs.

## Acceptance

- `ticketry new "t" -d task-1 --json` prints only valid JSON on stdout.
- Output is stable and documented; no prose leaks onto stdout in `--json` mode.
- Unblocks reliable scripted planning and [[[task-126](../work/task-126.task.md)]].
