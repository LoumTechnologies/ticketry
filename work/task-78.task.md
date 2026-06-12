---
id: 7f8d19fd-5d2d-4ee5-9d71-6f21267cf4b7
slug: task-78
status: todo
title: 'Pre-commit hook: convert depends_on slugs to UUIDs'
created_at: 2026-06-15T03:27:14.660770997Z
updated_at: 2026-06-15T03:27:14.660770997Z
---

## Problem
When creating tickets with `--depends-on some-slug`, the slug is stored in YAML frontmatter as-is. If the referenced ticket's UUID is different from its slug (UUIDs are canonical), downstream consumers (`ticketry list blocked`, cycle detection) can't resolve the dependency.

## Proposed solution
A pre-commit hook (installed by `ticketry init` or a new `ticketry install-hooks` command) that:
1. Scans staged `*.task.md` and `*.milestone.md` files
2. For each file, parses the `depends_on:` array
3. If any entry looks like a slug (not a UUID), resolves it to the canonical UUID using `ticketry-core`'s DB
4. Rewrites the frontmatter in-place and re-stages the file

## Considerations
- Must work even if the DB isn't fully indexed (graceful degradation)
- Should not block the commit — warn and rewrite, don't reject
- Should handle the case where the slug isn't found (keep as-is with a warning)
- Hook should be idempotent (no-op if all entries are already UUIDs)
- Consider a `ticketry fix` integration as well
