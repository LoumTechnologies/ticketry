---
id: 01c93e17-38a4-4aba-a948-8e377b7a7864
slug: task-91
status: done
title: Add ticket_type field to Frontmatter/Ticket; parse, persist, index
assignee: Silas Brooks
relations:
  contains:
  - 0fed1a32-c2ac-4c55-aba1-736941ad247c
depends_on:
- 42f3b00a-521a-4457-800f-01b75b41321a
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: haiku
---

Add a `ticket_type: Option<String>` field to `Frontmatter` and `Ticket` structs. Parse it from YAML frontmatter, persist it on write, and add a `ticket_type` column to the DB `tickets` table.

Default: `None` (backward-compatible — existing tickets without the field behave as the default type). When no `[[ticket_types]]` are configured, `ticket_type` is ignored everywhere.

DB migration: add the column with `ALTER TABLE tickets ADD COLUMN ticket_type TEXT` — SQLite allows adding nullable columns without a full migration.

The `upsert_ticket` function writes the value; `query_tickets` and `TicketFilter` gain an optional `ticket_type` filter field.

Do not validate the type name against config in this task — that is [task-92](../work/task-92.task.md)'s job.

## Acceptance Criteria

- [ ] `Frontmatter` and `Ticket` have `ticket_type: Option<String>`
- [ ] Parser reads `ticket_type` from YAML; missing field → `None`
- [ ] Serializer writes `ticket_type` only when `Some` (skip_serializing_if)
- [ ] DB schema gains `ticket_type TEXT` column; migration runs on open
- [ ] `upsert_ticket` stores the value; `query_tickets` can filter by it
- [ ] Existing ticket files without `ticket_type` parse without error
- [ ] `ticketry list -c slug,title,ticket_type` renders the column correctly
