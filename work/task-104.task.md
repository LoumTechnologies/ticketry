---
id: 375ba0d8-da1a-4b65-ad56-184b65cdb0b3
slug: task-104
status: todo
title: 'code review: cross-branch import commit message omits task slug (AGENTS.md violation)'
severity: bug
review: "2026-06-16"
file: crates/ticketry-core/src/lib.rs:79
created_at: 2026-06-16T15:59:00.196386895Z
updated_at: 2026-06-16T16:10:00Z
---

## Summary

The `import_ticket_from_branch` helper (used by the MCP `get_ticket` fallback when a ticket exists only on another branch / "ghost ticket") performs `git add` + `git commit` using a message of the form `Import <uuid> from '<branch>'`.

Per AGENTS.md (and agents_template.md, `ticketry init` scaffolding, and the commit convention documented throughout the project):

> **Always include the task slug in the first line of commit messages** (e.g. `task-42` or `feat(foo): ... (task-42)`).

This makes `ticketry commits <id>` tracing incomplete or require a sub-line match for these auto-commits. It also violates the project's own documented rule.

## Details

- Location: `crates/ticketry-core/src/lib.rs:79` inside `import_ticket_from_branch`:
  `git::stage_and_commit( repo_root, rel_str, &format!("Import {ticket_id} from '{}'", source.branch) )`
- `ticket_id` at this point is the UUID (canonical id); the `source` ticket object has both `.slug` and `.id`.
- `git.rs:stage_and_commit` simply forwards the message to `git commit -m <message>` via subprocess (no sanitization or convention helper).

## Suggestion

- Before the commit, resolve the slug: `let slug = source.slug.clone();`
- Use a message that satisfies the convention, e.g.:
  `format!("{slug}: import from {} ({})", source.branch, ticket_id)`
- Consider adding a small helper `git::stage_and_commit_with_slug` (or always require slug in the call site) so future internal commits don't regress.
- Check/update any tests that assert on commit messages involving imports.
- Severity: **bug** (contract + traceability violation).

## Acceptance criteria
- [ ] Import commits contain a task slug (or slug+id) in the subject
- [ ] `ticketry commits` on an imported ticket shows the import commit cleanly
- [ ] No other auto-commit sites in core/cli violate the rule

---

**Identified during full codebase review (2026-06-16). Original review notes preserved in conversation history.**
