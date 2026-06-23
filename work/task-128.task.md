---
id: 69df37c3-2bfa-410c-a415-b63b96096698
slug: task-128
status: todo
title: 'Bug: milestone slug not resolved by ''milestone show'' / ''list -m'' (silent exit 1)'
relations:
  contains:
  - dc58e10a-68a6-4e9f-b264-edf3e8b3a8db
created_at: 2026-06-23T14:15:50.439070Z
updated_at: 2026-06-23T14:15:50.439070Z
---


## Context

`ticketry milestone show milestone-20` exits non-zero with **no output at all**;
only the UUID form (`milestone show <uuid>`) works. `ticketry list -m <slug>` on
a freshly-created milestone likewise returns empty instead of resolving the slug.
Two failure modes, both silent: a slug that should resolve either errors with no
message or returns empty, indistinguishable from "no such milestone."

## Approach

- Resolve milestone **slugs** (e.g. `milestone-20`) wherever a milestone ref is
  accepted: `milestone show`, `list -m`, `new -m`, `milestone add/remove`.
- On an unresolvable ref, exit non-zero **with a clear message** naming the ref;
  never exit 1 silently or return empty.

## Acceptance

- `ticketry milestone show <slug>` works identically to the UUID form.
- `ticketry list -m <slug>` lists members.
- An unknown milestone ref prints an actionable error (not silent-empty).
- Related silent-failure class: [[[task-124](../work/task-124.task.md)]].
