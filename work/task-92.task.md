---
id: 332ed835-4f05-46da-83e2-33460033bb57
slug: task-92
status: done
title: Per-type field schema validation in health checks and pre-write guards
assignee: Silas Brooks
relations:
  contains:
  - 0fed1a32-c2ac-4c55-aba1-736941ad247c
depends_on:
- 01c93e17-38a4-4aba-a948-8e377b7a7864
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: sonnet
---

Implement field schema validation for typed tickets. When `[[ticket_types]]` are configured, validate a ticket's `extra` fields against the schema for its type. Two enforcement points:

1. **Pre-write** (`ticketry new`, `ticketry edit`, `ticketry set`): validate after parsing the proposed frontmatter, before writing. Error on missing required fields; error on enum values not in `allowed_values`; error on pattern mismatch.

2. **Health check** (`check_field_schema` in `health.rs`): scan all tickets on the branch, report schema violations as `HealthIssue` entries. `fixable: false`.

Markdown parsing is needed for body validation ([task-99](../work/task-99.task.md)). This task covers frontmatter only.

Validation function signature: `validate_ticket_fields(ticket, type_config) -> Vec<FieldViolation>` — pure, no I/O.

## Acceptance Criteria

- [ ] `validate_ticket_fields` is a pure function returning all violations
- [ ] Required field missing → Error severity violation
- [ ] Enum field with invalid value → Error severity violation
- [ ] Pattern mismatch on string field → Error severity violation
- [ ] Pre-write guard in `new`, `edit`, `set` fails on Error violations
- [ ] Health check `check_field_schema` surfaces violations for all tickets
- [ ] Tickets with no configured type skip validation entirely
- [ ] Unknown extra fields not in schema are allowed (open-world assumption)
