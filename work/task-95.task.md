---
id: 5a4d6a48-450b-4ee4-9759-cfb0abda810d
slug: task-95
status: todo
title: Migrate milestones to ticket type + relations; ticketry fix migration path
assignee: Devon Vance
preferred-model: sonnet
depends_on:
- a241e2e4-4a9a-4209-82e3-3ad255e00b31
milestones:
- 0fed1a32-c2ac-4c55-aba1-736941ad247c
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
---

Migrate the existing milestone system to use the generalized ticket types and relations system from tasks task-90 and task-94. This is a two-part change:

**Part 1 — Ticket files:** Convert `.milestone.md` files to `.task.md` files with `ticket_type: milestone`. Rewrite `is_milestone: true` frontmatter field to the new convention. Convert `milestones: [uuid, ...]` fields on task files to `relations: { contains: [uuid, ...] }` format.

**Part 2 — ticketry fix migration:** Add a `MILESTONE_MIGRATION` health check and fix that detects the old format and auto-converts it. This allows existing repos to migrate with a single `ticketry fix` run rather than manual edits. The fix must be idempotent.

After migration, `ticketry milestone` subcommands continue to work by targeting tickets of type `milestone` — no user-visible command changes.

## Acceptance Criteria

- [ ] Health check detects: `.milestone.md` files, `is_milestone: true`, `milestones: []` field
- [ ] `ticketry fix` auto-converts all three old-format indicators to new format
- [ ] Converted `.milestone.md` files become `.task.md` with `ticket_type: milestone`
- [ ] All `milestones: [...]` arrays rewritten to `relations: { contains: [...] }`
- [ ] `ticketry milestone list/show/add/remove` work identically after migration
- [ ] Fix is idempotent: running it twice produces no changes on second run
- [ ] Existing tests for milestone behavior pass after migration
