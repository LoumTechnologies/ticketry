---
id: c58a57bd-10e6-422f-878c-85307a9aeac4
slug: task-125
status: todo
title: 'ticketry edit --body-file: atomic body update + reindex'
relations:
  contains:
  - dc58e10a-68a6-4e9f-b264-edf3e8b3a8db
created_at: 2026-06-23T13:33:55.798678Z
updated_at: 2026-06-23T13:33:55.798678Z
---


## Context

Because bodies are written by editing files directly, an agent must remember
`ticketry index` afterward or the SQLite index drifts. A first-class edit path
removes that footgun.

## Approach

Add `ticketry edit <slug> --body-file <PATH>` (and `--body`, `--body-file -`)
that replaces the ticket body and reindexes atomically — the write-side mirror
of [[[task-120](../work/task-120.task.md)]].

## Acceptance

- `ticketry edit task-1 --body-file -` updates the body and reindexes in one call.
- `updated_at` is bumped; no manual `ticketry index` required.
