---
id: 9d6377e8-b772-4f3d-87f0-6ab1f8fb0111
slug: task-83
status: todo
title: Block pre-commit on Error-severity workflow rule violations
assignee: Devon Vance
preferred-model: haiku
depends_on:
- 921ab59b-9dd5-4f44-bdc7-e69df076cedc
- be33c4fb-e848-4d58-9f92-a99946558f4b
milestones:
- bbdd2573-5a4b-430e-bc39-1d84b95be2af
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
---

Extend the pre-commit hook to evaluate workflow rules against staged ticket files and exit non-zero if any `Error`-severity violations are found. The hook already calls `ticketry fix --staged`; add a second call or extend `--staged` mode to include rule checking.

The staged-file approach: for each staged `.task.md`, parse the new frontmatter from the staged blob (`git show :path`), compare against HEAD version to determine what changed, run `evaluate_rules` with the inferred `ProposedChange`, and collect violations. Exit non-zero if any `Error` violations found; print each clearly.

`Warning` violations print but do not block the commit.

## Acceptance Criteria

- [ ] Pre-commit hook exits non-zero when a staged ticket change violates an Error rule
- [ ] Violation output names the file, rule code, and message
- [ ] Warning violations print but allow the commit to proceed
- [ ] Hook correctly infers `ProposedChange` by diffing staged vs HEAD frontmatter
- [ ] Non-ticket staged files are skipped without error
- [ ] Hook is fast: does not re-index; reads staged blobs directly via git
- [ ] If no workflow rules are configured, hook adds no overhead
