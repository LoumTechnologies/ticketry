---
id: 6fa6fd0d-d8b7-4660-8f3b-00303d680e18
slug: task-129
status: todo
title: field command silently corrupts frontmatter when key is a built-in field (e.g. title)
relations:
  contains:
  - 9d4760da-d89e-40da-b560-b25761afa510
priority: high
created_at: 2026-07-01T23:50:31.088848337Z
updated_at: 2026-07-01T23:50:47.194642513Z
---

## Problem

`ticketry field <id> title <value>` is meant for custom frontmatter
fields, but title is a built-in/canonical field. Because `field`
naively appends `key: value` rather than checking for an existing
key, running it against `title` produces a YAML file with **two**
`title:` entries. `ticketry show` then fails to parse the ticket.

Discovered while renaming a ticket in another repo — there was no
`edit --title`, so `field <id> title <value>` was the only apparent
way to rename, and it corrupted the file.

## Expected behavior

`field` should refuse to touch built-in/canonical keys (title,
status, slug, id, type, assignee, priority, depends_on, milestone,
etc.) and error out pointing to the correct command instead
(e.g. "use `ticketry edit --title` to rename a ticket").

## Acceptance criteria

- `ticketry field <id> title <value>` errors instead of writing.
- Error message names the canonical command/flag to use instead.
- Existing tickets with (accidentally) duplicated keys should be
  detected/fixable — consider what `ticketry show`/`index` does
  when it hits duplicate YAML keys today (currently a hard parse
  failure with no recovery guidance).
- Add a regression test covering `field` against every built-in key.
