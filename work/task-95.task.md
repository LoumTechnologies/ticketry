---
id: 5a4d6a48-450b-4ee4-9759-cfb0abda810d
slug: task-95
status: done
title: Migrate milestones to ticket type + relations; ticketry fix migration path
assignee: Devon Vance
relations:
  contains:
  - 0fed1a32-c2ac-4c55-aba1-736941ad247c
depends_on:
- a241e2e4-4a9a-4209-82e3-3ad255e00b31
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: sonnet
---

Migrate the existing milestone system to use the generalized ticket types and relations system from tasks [task-90](../work/task-90.task.md) and [task-94](../work/task-94.task.md). This is a two-part change:

**Part 1 — Ticket files:** Convert `.milestone.md` files to `.task.md` files with `ticket_type: milestone`. Rewrite `is_milestone: true` frontmatter field to the new convention. Convert `milestones: [uuid, ...]` fields on task files to `relations: { contains: [uuid, ...] }` format.

**Part 2 — ticketry fix migration:** Add a `MILESTONE_MIGRATION` health check and fix that detects the old format and auto-converts it. This allows existing repos to migrate with a single `ticketry fix` run rather than manual edits. The fix must be idempotent.

After migration, `ticketry milestone` subcommands continue to work by targeting tickets of type `milestone` — no user-visible command changes.

## Acceptance Criteria

- [x] Health check detects: `.milestone.md` files, `is_milestone: true`, `milestones: []` field
- [x] `ticketry fix` auto-converts all three old-format indicators to new format
- [x] Converted `.milestone.md` files become `.task.md` with `ticket_type: milestone`
- [x] All `milestones: [...]` arrays rewritten to `relations: { contains: [...] }`
- [x] `ticketry milestone list/show/add/remove` work identically after migration
- [x] Fix is idempotent: running it twice produces no changes on second run
- [x] Existing tests for milestone behavior pass after migration
