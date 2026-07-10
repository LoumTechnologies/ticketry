---
id: 61544d22-06d6-409a-9c58-2ef985e4a7c7
slug: task-187
status: todo
title: Generated pre-commit hook word-splits `git diff --name-only` — breaks on paths with spaces
relations:
  contains:
  - 3a1d12f3-58ad-4d84-b875-9617057dde9b
created_at: 2026-07-10T01:39:17.493598Z
updated_at: 2026-07-10T03:15:48.323591Z
preferred-model: sonnet
---

**Severity: low. Verdict: CONFIRMED (code inspection).**

Both loops in the generated hook use
`for file in $(git diff --cached --name-only --diff-filter=ACM | grep ...)`,
which word-splits on whitespace: a ticket path containing a space is
processed as two bogus paths (the `[ -f "$file" ]` guard then skips
them, so checks are silently bypassed for those files).

**Fix:** `git diff -z … | while IFS= read -rd '' file` (or at minimum
`IFS=$'\n'`). Regenerated section ships via `ticketry init`, so existing
repos pick it up on re-init.

**Where:** `crates/ticketry-cli/src/commands/init.rs:174,187`
(PRE_COMMIT_SECTION).
