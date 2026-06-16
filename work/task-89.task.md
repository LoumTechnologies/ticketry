---
id: 137d54bf-8aa7-4f68-973a-bc05197ef0ac
slug: task-89
status: done
title: Fix .gitignore health check to track /.ticketry/index.db not /.ticketry/
assignee: Devon Vance
relations:
  contains:
  - 0fed1a32-c2ac-4c55-aba1-736941ad247c
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: haiku
---

The current `check_gitignore` health check and `fix_gitignore` auto-fix add `/.ticketry/` to `.gitignore`, which excludes the entire directory. This blocks committing `.ticketry/templates/` (needed by [task-97](../work/task-97.task.md)) and any other future committed files in `.ticketry/`.

Change the check and fix to use `/.ticketry/index.db` instead. Update:
- `check_gitignore` match logic in `health.rs`
- `fix_gitignore` written entry in `health.rs`
- The `NO_GITIGNORE` fix (creates `.gitignore` with the entry)
- Any existing test fixtures or test assertions that check for `/.ticketry/`

For repos that already have `/.ticketry/` in `.gitignore`: `ticketry fix` should replace the broad entry with the specific one. This is safe — `.ticketry/index.db` is the only file in that directory that must not be committed.

## Acceptance Criteria

- [ ] `check_gitignore` accepts `/.ticketry/index.db` as a valid entry (no warning)
- [ ] `fix_gitignore` writes `/.ticketry/index.db` not `/.ticketry/`
- [ ] Existing broad `/.ticketry/` entry is replaced by fix, not duplicated
- [ ] `check_db_not_tracked` still catches index.db tracked by git
- [ ] Tests updated to expect the new entry format
