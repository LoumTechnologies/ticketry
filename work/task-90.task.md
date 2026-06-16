---
id: 42f3b00a-521a-4457-800f-01b75b41321a
slug: task-90
status: done
title: Design [[ticket_types]] config schema with prefix, field schemas, children, relations
assignee: Marcus Thorne
relations:
  contains:
  - 0fed1a32-c2ac-4c55-aba1-736941ad247c
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: opus
---

Define the TOML schema for `[[ticket_types]]` in `.ticketry.toml`. This is the foundation for custom ticket types, per-type field schemas, hierarchy rules, and the relations system. All downstream tasks ([task-91](../work/task-91.task.md) through [task-96](../work/task-96.task.md)) depend on this design being stable.

Each type has:
- `name` — type identifier (e.g. `"epic"`, `"task"`, `"bug"`)
- `prefix` — slug prefix (replaces global `id_prefix` per type)
- `allowed_children` — list of type names that may use `parent_id` to point to this type
- `allowed_parents` — list of type names this type may point to via `parent_id` (complement of above)
- `relations` — list of named many-to-many associations (see below)
- `fields` — list of field schema entries (see below)

**Field schema entry:**
- `name`, `type` (`string`, `boolean`, `integer`, `date`, `enum`, `list`)
- `required` (bool), `description`, `allowed_values` (for enum), `pattern` (regex for string)

**Relation entry:**
- `name` — e.g. `"contains"`
- `target_types` — list of type names
- `direction` — always `"many-to-many"` for now

The children/parents distinction: `allowed_children` is the authoritative list; `allowed_parents` is derived (or can be specified for clarity). Enforcement only needs one direction.

Backward compat: if no `[[ticket_types]]` entries exist, ticketry behaves exactly as today — a single implicit `task` type with no restrictions.

## Acceptance Criteria

- [ ] TOML schema documented with full examples in `docs/ticket-types.md`
- [ ] Parseable into `Vec<TicketTypeConfig>` in `ticketry-core::config`
- [ ] Field schema `type` values are an exhaustive enum; unknown values error at load time
- [ ] `allowed_children` and `relations` are both optional (default: empty)
- [ ] No `[[ticket_types]]` entries → backward-compatible behavior, no errors
- [ ] Design covers how to fold current milestones into a `milestone` type (input for [task-94](../work/task-94.task.md)/95)
