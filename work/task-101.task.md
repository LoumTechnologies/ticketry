---
id: 563ac494-450a-4ea1-9fc9-635da4aeec3c
slug: task-101
status: done
title: Include workflow rules and automations in ticketry agents output
assignee: Silas Brooks
relations:
  contains:
  - 8c7cda35-7952-4921-9763-7f5590b7ae02
depends_on:
- bff4c0b9-9384-4a49-9717-4eae54908c3a
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: haiku
---

Extend `ticketry agents` output ([task-100](../work/task-100.task.md)) to include a `## Workflow Rules` section and a `## Automations` section rendered from the configured rules and automations.

**Rules section format:**
```
## Workflow Rules
- `REVIEW_REQUIRED_BEFORE_MERGE` (error): Cannot set status to `merged` without
  `reviewed_by` set to one of: alice, bob, carol.
- `NO_CANCEL_AFTER_MERGE` (error): Cannot set status to `cancelled` if `pr_merged` is true.
```

**Automations section format:**
```
## Automations
- `AUTO_CLOSE_PARENT`: When status becomes `done` → set parent status to `done`
  (if all siblings are done)
- `AUTO_CLOSE_MILESTONE`: When status becomes `done` → set container milestone status
  to `done` (if all contained tickets are done)
```

Rules and automations are sorted by `code` for stable output.

## Acceptance Criteria

- [ ] `## Workflow Rules` section lists all configured rules with code, severity, message
- [ ] `## Automations` section lists all configured automations with trigger and action summary
- [ ] Both sections sorted by `code` for stable output
- [ ] No rules configured → section omitted (not an empty heading)
- [ ] Output is readable by a non-technical agent: no TOML syntax, plain English
