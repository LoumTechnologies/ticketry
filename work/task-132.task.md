---
id: da9c6450-661e-416d-978d-5de928a816cb
slug: task-132
status: done
title: Support atomic multi-field updates in ticketry edit (title, depends-on, body together)
relations:
  contains:
  - 9d4760da-d89e-40da-b560-b25761afa510
depends_on:
- a8b83218-7085-4594-819f-1cbc2a9b3a32
created_at: 2026-07-01T23:50:31.152289310Z
updated_at: 2026-07-01T23:50:31.152289310Z
---

## Problem

Updating several attributes of one ticket in a single logical
change (e.g. rename + drop a dependency + rewrite the body)
currently takes multiple separate commands: `edit --body-file`,
then a `field title` workaround, then a manual file edit plus
`ticketry index`. Each step is a separate reindex and a separate
point of failure, and the workaround for title was actively
corrupting data (see [[field-corrupts-builtin]]).

## Expected behavior

`ticketry edit` accepts multiple mutation flags in one call and
applies them atomically (single write + single reindex), e.g.:

```
ticketry edit task-47 --title "New title" \
  --body-file new-body.md \
  --depends-on-clear \
  --depends-on other-slug
```

## Acceptance criteria

- `edit` accepts `--title` ([[edit-title-flag]]), `--body`/`--body-file`,
  and dependency-mutation flags (`--depends-on`, `--depends-on-remove`,
  `--depends-on-clear`, naming TBD) in any combination in one invocation.
- All requested changes are applied in a single atomic write; a failure
  partway through leaves the ticket file unmodified (no partial state).
- Single reindex call at the end, not one per flag.
