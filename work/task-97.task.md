---
id: 91079d1a-b477-499e-a717-ebb5e8930cbf
slug: task-97
status: done
title: Load .ticketry/templates/<type>.md body template on ticketry new
assignee: Silas Brooks
relations:
  contains:
  - 4f2c328b-9b05-4d67-a8a4-b144bf4e8d7d
depends_on:
- 137d54bf-8aa7-4f68-973a-bc05197ef0ac
- 845c130c-a5c3-43c3-9cf1-da960f975eac
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: haiku
---

When `ticketry new` creates a ticket, pre-populate the body from `.ticketry/templates/<type>.md` if the file exists. Template files are committed to the repo (made possible by [task-89](../work/task-89.task.md)'s gitignore fix).

For tickets without a type, look for `.ticketry/templates/default.md`. If no matching template file exists, behavior is unchanged (empty body).

Template variable substitution: `{{title}}`, `{{slug}}`, `{{date}}` (ISO 8601), `{{assignee}}` (or empty string). No logic, no loops — simple string replacement only.

When `--edit` is passed to `ticketry new`, the pre-populated body opens in the editor.

## Acceptance Criteria

- [x] `ticketry new --type epic` uses `.ticketry/templates/epic.md` as body if present
- [x] `ticketry new` (no type) uses `.ticketry/templates/default.md` if present
- [x] Missing template file → empty body, no error
- [x] `{{title}}`, `{{slug}}`, `{{date}}`, `{{assignee}}` are substituted correctly
- [x] Unknown `{{variables}}` are left as-is (no error)
- [x] Template content appears in the file written to disk
- [x] `--edit` opens the pre-populated body in `$EDITOR`
