---
id: eab1d746-a085-4ce8-b7b0-7b870e747596
slug: task-131
status: done
title: Add --json support to ticketry edit
relations:
  contains:
  - 9d4760da-d89e-40da-b560-b25761afa510
created_at: 2026-07-01T23:50:31.137408713Z
updated_at: 2026-07-01T23:50:31.137408713Z
---

## Problem

`new`, `field`, and `plan apply` all support `--json` for
machine-readable output, but `edit` errors when passed `--json`.
This is an inconsistent flag surface across otherwise-similar
write commands, and forces agents to fall back to prose-scraping
after an edit.

## Expected behavior

`ticketry edit <id> ... --json` emits a JSON object describing the
updated ticket (id, slug, path, full_path — matching the shape
`new --json` already returns), with prose/warnings on stderr.

## Acceptance criteria

- `edit --json` no longer errors and returns parseable JSON on stdout.
- Output shape matches `new --json` for consistency.
- Documented in AGENTS.md's "Agent-ergonomic creation, output, and
  batch planning" section alongside the other --json commands.
