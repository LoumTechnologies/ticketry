---
id: e6c6c918-4087-4cb8-84db-ae303088685e
slug: task-98
status: done
title: Ship default body templates for built-in ticket types in ticketry init
assignee: Devon Vance
relations:
  contains:
  - 4f2c328b-9b05-4d67-a8a4-b144bf4e8d7d
depends_on:
- 91079d1a-b477-499e-a717-ebb5e8930cbf
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: haiku
---

`ticketry init` should write starter templates to `.ticketry/templates/` for any types defined in `.ticketry.toml`. For the built-in default types (task, epic, bug), ship sensible templates embedded in the binary.

Templates for default types:
- `task.md` — minimal: `## Context`, `## Approach`
- `epic.md` — `## Goals`, `## Non-Goals`, `## Success Criteria`
- `bug.md` — `## Steps to Reproduce`, `## Expected Behavior`, `## Actual Behavior`

`ticketry init` writes these only if the file does not already exist (never overwrites user-customized templates). It is idempotent.

## Acceptance Criteria

- [x] `ticketry init` creates `.ticketry/templates/` directory if absent
- [x] Default templates written for task, epic, bug types
- [x] Existing template files not overwritten by `ticketry init`
- [x] Templates are valid Markdown with correct heading structure
- [x] `ticketry new --type epic` picks up the generated epic template
- [x] `.ticketry/templates/` directory is committed to git (not gitignored)
