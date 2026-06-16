---
id: 68baac65-37e6-4cf8-905d-2e13e9cfab25
slug: task-93
status: done
title: 'Hierarchy enforcement: validate allowed_children/allowed_parents on parent_id writes'
assignee: Silas Brooks
relations:
  contains:
  - 0fed1a32-c2ac-4c55-aba1-736941ad247c
depends_on:
- 01c93e17-38a4-4aba-a948-8e377b7a7864
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: sonnet
---

When `[[ticket_types]]` are configured with `allowed_children`, enforce hierarchy constraints whenever `parent_id` is written. This applies to: `ticketry new --parent`, `ticketry edit` (when `parent_id` changes), and direct frontmatter edits caught by the health check.

Validation: look up the parent ticket's type, check that the child's type appears in the parent type's `allowed_children`. If not, error with a clear message: `"An epic cannot have a child of type epic"`.

Also add a health check `check_hierarchy_rules` that scans all parent-child pairs on the current branch and reports violations.

If no `[[ticket_types]]` are configured, skip all hierarchy checks.

## Acceptance Criteria

- [ ] `ticketry new --parent <id>` fails when child type not in parent's `allowed_children`
- [ ] Error message names both types and the constraint: `"<parent_type> does not allow <child_type> children"`
- [ ] `check_hierarchy_rules` health check finds all existing violations
- [ ] Violations surface in `ticketry fix` as `manual` (not auto-fixable)
- [ ] No `[[ticket_types]]` configured → no hierarchy checks, no errors
- [ ] Tickets without a configured type are exempt from hierarchy checks

## Log

### 2026-06-15 — implemented + verified (agent crashed pre-commit; orchestrator finished integration)
The implementing agent (Silas/sonnet) completed all code changes but its session was cut
off by an infrastructure error (socket closed) before it committed, ran fmt, or logged.
The orchestrator inspected the uncommitted worktree (on current master, clean diff),
applied rustfmt, and verified everything before landing.

Implementation:
- `commands/workflow_guard.rs`: `check_hierarchy_violation(parent_type, child_type, config)`
  helper — exempts empty `ticket_types`, untyped parent/child, unconfigured parent type,
  and parents with empty `allowed_children`. Prints `error[HIERARCHY]: <p> does not allow
  <c> children` and returns true on violation.
- `commands/new.rs`: `--parent` path looks up the parent ticket, validates child type
  against the parent's `allowed_children`, bails on violation.
- `commands/edit.rs`: when `parent_id` changes, runs the same validation (also errors if
  the new parent isn't found).
- `health.rs`: `check_hierarchy_rules` scans all parent-child pairs, emits
  `HIERARCHY_VIOLATION` as `Severity::Error` with `fixable=false` (manual). Registered via
  one line appended to `run_checks`.

Verification (orchestrator):
- build / `cargo test --workspace` / `cargo clippy -- -D warnings` / `cargo fmt --check`: all pass.
- E2E smoke test (temp repo, epic allows only task children):
  - `new --type task --parent <epic>` → Created epic-1.1 (success)
  - `new --type epic --parent <epic>` → `error[HIERARCHY]: epic does not allow epic children`; not created
  - hand-built epic-under-epic violation → `ticketry fix` reports
    `error HIERARCHY_VIOLATION ... manual` (not auto-fixed)
