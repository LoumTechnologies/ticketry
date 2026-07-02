---
id: 99abecac-e4a6-4ef0-8da4-b198c5458d84
slug: task-135
status: done
title: 'field command reintroduces legacy milestones: field on unrelated writes'
relations:
  contains:
  - 9d4760da-d89e-40da-b560-b25761afa510
depends_on:
- 6fa6fd0d-d8b7-4660-8f3b-00303d680e18
priority: high
created_at: 2026-07-01T23:52:34.354213650Z
updated_at: 2026-07-01T23:52:51.577197275Z
---

## Problem

Commit 20647b3 ("fix: stop reintroducing legacy milestones field in
milestone add/remove") fixed this for `milestone add`/`remove`, but the
same bug exists in the general `ticketry field <id> <key> <value>` path.

Reproduced live: running `ticketry field task-129 priority high` on a
ticket that only had the canonical `relations: contains: [...]` block
rewrote the file to also include a legacy `milestones:` array with the
same UUID, and `ticketry index`/most other commands immediately started
emitting a MILESTONE_MIGRATION warning ("N ticket file(s) use legacy
milestone format").

## Expected behavior

Any write path that rewrites a ticket's frontmatter (field set/unset,
edit, plan apply, etc.) should serialize using only the canonical
`relations.contains` representation and never reintroduce the legacy
`milestones:` key, regardless of which field is being changed.

## Acceptance criteria

- Setting an unrelated custom field via `ticketry field` does not add or
  duplicate a `milestones:` block.
- Add a regression test that sets a custom field on a ticket already
  belonging to a milestone and asserts the serialized frontmatter has no
  `milestones:` key.
- Audit other write paths (`edit`, `plan apply`, `new`) for the same
  class of bug, not just `field`.
