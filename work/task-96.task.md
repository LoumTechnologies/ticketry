---
id: 845c130c-a5c3-43c3-9cf1-da960f975eac
slug: task-96
status: todo
title: ticketry new --type <type> flag; default type from config
assignee: Silas Brooks
preferred-model: haiku
depends_on:
- 01c93e17-38a4-4aba-a948-8e377b7a7864
milestones:
- 0fed1a32-c2ac-4c55-aba1-736941ad247c
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
---

Add `--type <type>` flag to `ticketry new`. When provided, sets `ticket_type` in the created ticket's frontmatter and uses that type's `prefix` for the slug instead of the global `id_prefix`.

If `--type` is omitted and a `default_type` is set in `[ticket]` config, use that. If neither is set, behavior is unchanged from today (no `ticket_type` field, global `id_prefix`).

Validate the type name against configured `[[ticket_types]]` at creation time — unknown type names error immediately.

MCP: `create_ticket` tool gains an optional `ticket_type` parameter with the same semantics.

## Acceptance Criteria

- [ ] `ticketry new --type epic "My Epic"` creates a ticket with `ticket_type: epic` and slug `epic-N`
- [ ] Unknown `--type` value produces a clear error listing valid types
- [ ] Omitting `--type` with no `default_type` → behavior unchanged from today
- [ ] `default_type` in config is used when `--type` is omitted
- [ ] MCP `create_ticket` accepts optional `ticket_type` parameter
- [ ] Slug counter is per-type-prefix (epic-1, epic-2 independent from task-1, task-2)
