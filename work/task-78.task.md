---
id: 7f8d19fd-5d2d-4ee5-9d71-6f21267cf4b7
slug: task-78
status: done
assignee: Nate Loum
title: 'Pre-commit hook: convert depends_on slugs to UUIDs'
created_at: 2026-06-15T03:27:14.660770997Z
updated_at: 2026-06-15T03:27:14.660770997Z
---

## What was done

### Assignee pre-commit hook
Blocks commits where a `*.task.md` or `*.milestone.md` has `status: in-progress`
without an assignee. Installed by `ticketry init` into `.git/hooks/pre-commit`
with sentinel markers (`### TICKETRY CHECKS ###` / `### END TICKETRY CHECKS ###`)
for idempotent updates alongside existing hooks.

### depends_on slug → UUID pre-commit hook
Calls `ticketry fix-depends <file>` for each staged ticket file. This triggers
a reindex which auto-resolves slug references to canonical UUIDs via
`Database::normalize_depends_on_in_frontmatter`. File is re-staged after
resolution.

### `ticketry fix-depends` command
New CLI command that resolves depends_on slugs in ticket files using the
existing DB normalization logic.
