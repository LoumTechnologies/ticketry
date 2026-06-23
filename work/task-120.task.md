---
id: 942da9a9-d18e-43b2-abfc-c2daeb7b6912
slug: task-120
status: todo
title: Accept ticket body at creation (--body / --body-file -)
relations:
  contains:
  - dc58e10a-68a6-4e9f-b264-edf3e8b3a8db
created_at: 2026-06-23T13:33:32.834722Z
updated_at: 2026-06-23T13:33:32.834722Z
---


## Context

`ticketry new` only accepts a title. To give a ticket a body, an agent must
`new` → Read the file → Edit the body in → `ticketry index`. Across a planning
session of N tickets this four-step loop is ~80% of the effort and the single
biggest source of friction for agent-driven planning.

## Approach

Add body input to `new`:

- `--body <TEXT>` for inline bodies.
- `--body-file <PATH>` to read from a file; `--body-file -` reads stdin
  (the agent-ergonomic path — emit the markdown on stdin in one shot).

The body is written below the frontmatter and indexed in the same call, so
creation is a single command with no read/edit/reindex round-trip.

## Acceptance

- `ticketry new "t" --body-file -` reads stdin and stores it as the body.
- `--body` and `--body-file` are mutually exclusive; `-` means stdin.
- The new ticket is indexed atomically (no separate `ticketry index` needed).
- Body composes with the default-type template from [[[task-121](../work/task-121.task.md)]] (template
  fills only when no explicit body is supplied).
