---
id: 68baac65-37e6-4cf8-905d-2e13e9cfab25
slug: task-93
status: todo
title: "Hierarchy enforcement: validate allowed_children/allowed_parents on parent_id writes"
assignee: Silas Brooks
preferred-model: sonnet
depends_on:
- 01c93e17-38a4-4aba-a948-8e377b7a7864
milestones:
- 0fed1a32-c2ac-4c55-aba1-736941ad247c
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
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
