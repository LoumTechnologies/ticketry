---
id: e6c6c918-4087-4cb8-84db-ae303088685e
slug: task-98
status: todo
title: Ship default body templates for built-in ticket types in ticketry init
assignee: Devon Vance
preferred-model: haiku
depends_on:
- 91079d1a-b477-499e-a717-ebb5e8930cbf
milestones:
- 4f2c328b-9b05-4d67-a8a4-b144bf4e8d7d
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
---

`ticketry init` should write starter templates to `.ticketry/templates/` for any types defined in `.ticketry.toml`. For the built-in default types (task, epic, bug), ship sensible templates embedded in the binary.

Templates for default types:
- `task.md` — minimal: `## Context`, `## Approach`
- `epic.md` — `## Goals`, `## Non-Goals`, `## Success Criteria`
- `bug.md` — `## Steps to Reproduce`, `## Expected Behavior`, `## Actual Behavior`

`ticketry init` writes these only if the file does not already exist (never overwrites user-customized templates). It is idempotent.

## Acceptance Criteria

- [ ] `ticketry init` creates `.ticketry/templates/` directory if absent
- [ ] Default templates written for task, epic, bug types
- [ ] Existing template files not overwritten by `ticketry init`
- [ ] Templates are valid Markdown with correct heading structure
- [ ] `ticketry new --type epic` picks up the generated epic template
- [ ] `.ticketry/templates/` directory is committed to git (not gitignored)
