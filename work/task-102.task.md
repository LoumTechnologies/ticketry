---
id: 1440d088-7821-4733-822d-5a6665e7a5f0
slug: task-102
status: done
title: Include body templates and heading rules in ticketry agents output
assignee: Silas Brooks
relations:
  contains:
  - 8c7cda35-7952-4921-9763-7f5590b7ae02
depends_on:
- bff4c0b9-9384-4a49-9717-4eae54908c3a
- 91079d1a-b477-499e-a717-ebb5e8930cbf
- 08c07031-092c-46e0-b3c5-26ad9dc11e5e
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: haiku
---

Extend each ticket type's subsection in `ticketry agents` output ([task-100](../work/task-100.task.md)) to include:

1. **Template preview** — if `.ticketry/templates/<type>.md` exists, include its content as a fenced Markdown block so agents know the expected body structure.

2. **Required sections** — if `body_rules` are configured for the type, list the required headings and their severity.

Format:
```
### Epic (`epic-N`)
...
**Required body sections:** Goals (h2, error), Success Criteria (h2, error)

**Body template:**
\```markdown
## Goals

## Non-Goals

## Success Criteria
\```
```

If no template and no body rules exist for a type, omit both sub-sections.

## Acceptance Criteria

- [x] Template content appears as a fenced block under the type section
- [x] Required heading rules listed with level and severity
- [x] Template file missing → template sub-section omitted, no error
- [x] No `body_rules` configured → required sections sub-section omitted
- [x] Template content is shown verbatim (no variable substitution in output)
