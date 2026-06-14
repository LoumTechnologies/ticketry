---
id: 08c07031-092c-46e0-b3c5-26ad9dc11e5e
slug: task-99
status: todo
title: Body heading validation rules per ticket type (configurable severity)
assignee: Silas Brooks
preferred-model: sonnet
depends_on:
- 332ed835-4f05-46da-83e2-33460033bb57
milestones:
- 4f2c328b-9b05-4d67-a8a4-b144bf4e8d7d
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
---

Add optional `[[ticket_types.body_rules]]` entries to the ticket type config schema (extending task-90's design). Each entry specifies a required Markdown heading and a severity.

```toml
[[ticket_types.body_rules]]
type = "required_heading"
heading = "Goals"
level = 2
severity = "warning"
```

Validation uses a proper Markdown parser (not line-by-line string matching) so headings inside fenced code blocks do not count.

Enforcement points:
1. **Pre-write** in `ticketry new` and `ticketry edit` — emit warning or error per rule severity
2. **Health check** `check_body_rules` — scans ticket bodies on current branch

`ticketry fix` surfaces violations as `manual` (not auto-fixable — adding a section requires human content).

## Acceptance Criteria

- [ ] `[[ticket_types.body_rules]]` with `type = "required_heading"` parses correctly
- [ ] Heading detection uses a Markdown parser; code-block headings are excluded
- [ ] `severity = "error"` blocks `ticketry new`/`edit`; `"warning"` allows but warns
- [ ] Health check finds all body-rule violations across current branch
- [ ] Violations in `ticketry fix` are labeled `manual`
- [ ] No `body_rules` configured → no body parsing, no overhead
- [ ] Heading match is case-insensitive
