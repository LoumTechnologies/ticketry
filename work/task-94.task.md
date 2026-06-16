---
id: a241e2e4-4a9a-4209-82e3-3ad255e00b31
slug: task-94
status: done
title: Generalized many-to-many relations system replacing hardcoded milestones[]
assignee: Dr. Elysia Vance
relations:
  contains:
  - 0fed1a32-c2ac-4c55-aba1-736941ad247c
depends_on:
- 42f3b00a-521a-4457-800f-01b75b41321a
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: opus
---

Replace the hardcoded `milestones: [uuid, ...]` field on tickets with a generalized `relations` map in the frontmatter and a corresponding DB table. The existing milestone behavior must be fully preserved as an instance of the new system.

**Frontmatter representation:**
```yaml
relations:
  contains:
  - <uuid>
  - <uuid>
```

The key is the relation name (defined in the source type's `[[ticket_types.relations]]`); the value is a list of UUIDs of the source tickets (i.e., the containers). The field lives on the contained ticket, mirroring how `milestones: []` works today.

**DB schema:** A new `ticket_relations` table: `(source_id TEXT, relation_name TEXT, target_id TEXT, branch TEXT)`. The `tickets` table retains a `milestones` column during the transition period ([task-95](../work/task-95.task.md) handles migration).

**API surface:** `db.get_relations(ticket_id, relation_name, branch)` and `db.get_relation_sources(ticket_id, relation_name, branch)`. The automation executor's `on = "relation_sources"` action uses `get_relation_sources`.

## Acceptance Criteria

- [ ] `relations` map parses from YAML frontmatter and serializes back without data loss
- [ ] `ticket_relations` DB table created on schema migration
- [ ] `get_relations` and `get_relation_sources` queries are correct and tested
- [ ] `milestones: []` field still round-trips correctly (for migration period)
- [ ] MCP `list_tickets` and `get_ticket` include `relations` in responses
- [ ] `ticketry milestone add/remove` commands updated to write `relations` map
- [ ] No behavioral change to existing milestone functionality
