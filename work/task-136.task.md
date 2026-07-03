---
id: 3aff9f63-65fd-4f2d-83a3-af5065e760e7
slug: task-136
status: done
title: 'field command: support built-in priority, assignee, labels, parent_id'
created_at: 2026-07-03T19:35:37.591564Z
updated_at: 2026-07-03T19:35:37.591564Z
---

Extends `ticketry field` to get/set/unset the built-in `priority`, `assignee`, `labels`, and `parent_id` frontmatter fields, which previously had no non-interactive setter (only reachable via the \$EDITOR loop in `edit`).

- `priority`: validated against critical/high/medium/low.
- `assignee`: plain string, rejects empty/whitespace-only.
- `labels`: comma-separated list, replaces the whole set (no incremental add/remove).
- `parent_id`: resolves slug-or-UUID, rejects self-parenting and ancestor cycles (new ancestor-walk check), runs the existing allowed_children hierarchy check.

All four support --unset/--json and go through the existing field-schema/workflow-rule guards and automations.