---
id: 7f8d19fd-5d2d-4ee5-9d71-6f21267cf4b7
slug: task-78
status: in-progress
assignee: Nate Loum
title: 'Pre-commit hook: convert depends_on slugs to UUIDs'
created_at: 2026-06-15T03:27:14.660770997Z
updated_at: 2026-06-15T03:27:14.660770997Z
---

## Done
- Assignee-required pre-commit hook: blocks commits where a ticket is
  `in-progress` without an assignee. Installed by `ticketry init` into
  `.git/hooks/pre-commit` with sentinel markers for idempotent updates.

## Remaining
- depends_on slug → UUID conversion hook: scans staged `.task.md` and
  `.milestone.md` files, resolves slug references in `depends_on:` to
  canonical UUIDs, rewrites frontmatter in-place and re-stages.

## Considerations
- Must work even if the DB isn't fully indexed (graceful degradation)
- Should not block the commit — warn and rewrite, don't reject
- Should handle the case where the slug isn't found (keep as-is with a warning)
- Hook should be idempotent (no-op if all entries are already UUIDs)
- Needs access to the ticketry SQLite DB to resolve slugs → UUIDs
