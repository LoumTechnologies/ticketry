---
id: e6e17743-687b-4d3c-873d-62183ab06b9b
slug: task-121
status: todo
title: Apply default-type template to implicit task type
relations:
  contains:
  - dc58e10a-68a6-4e9f-b264-edf3e8b3a8db
created_at: 2026-06-23T13:33:37.261827Z
updated_at: 2026-06-23T13:33:37.261827Z
---


## Context

`.ticketry/templates/task.md` exists (shipped by the "Markdown Templates per
Ticket Type" milestone) but is never applied to new tickets, because the
template binds to a configured `[[ticket_types]]` entry and the *implicit*
default `task` type has no such entry. Result: every `ticketry new` produces an
empty body, and the documented template is silently dead code. This is a
correctness/docs-trust bug, not a feature request.

## Approach

When no explicit type is configured, resolve the default type
(`[ticket].default_type`, falling back to `task`) and apply its template from
`.ticketry/templates/<type>.md` if present. Explicit `--body` / `--body-file`
(see [[[task-120](../work/task-120.task.md)]]) always wins over the template.

## Acceptance

- `ticketry new "t"` in a repo with `.ticketry/templates/task.md` produces a
  body containing the template (e.g. `## Context` / `## Approach`).
- Works for the implicit default type with no `[[ticket_types]]` declared.
- An explicit body suppresses the template.
