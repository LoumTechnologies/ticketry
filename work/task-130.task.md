---
id: a8b83218-7085-4594-819f-1cbc2a9b3a32
slug: task-130
status: done
title: Add --title flag to ticketry edit
relations:
  contains:
  - 9d4760da-d89e-40da-b560-b25761afa510
depends_on:
- 6fa6fd0d-d8b7-4660-8f3b-00303d680e18
priority: high
created_at: 2026-07-01T23:50:31.117225077Z
updated_at: 2026-07-01T23:50:50.919458663Z
---

## Problem

`ticketry edit` only supports `--body`/`--body-file`. Renaming a
ticket has no first-class command, forcing a fallback to
`ticketry field <id> title <value>`, which is broken (see
[[field-corrupts-builtin]]) and not intended for built-in fields
anyway.

## Expected behavior

`ticketry edit <id> --title "New Title"` updates the canonical
`title` field in place and reindexes atomically, consistent with
how `--body`/`--body-file` already work.

## Acceptance criteria

- `--title` updates frontmatter in place (no duplicate keys).
- Combinable with `--body`/`--body-file` in a single `edit` call.
- Covered by a cram doc test in docs/edit.md (or equivalent).
