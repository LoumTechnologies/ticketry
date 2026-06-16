---
id: be33c4fb-e848-4d58-9f92-a99946558f4b
slug: task-82
status: done
title: Add workflow rule violations to run_checks() health checks
assignee: Silas Brooks
relations:
  contains:
  - bbdd2573-5a4b-430e-bc39-1d84b95be2af
depends_on:
- 2a48a800-5082-4381-9984-ed73985b74de
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: sonnet
---

Add a `check_workflow_rules` function to `health.rs` and register it in `run_checks()`. This catches violations that entered the repo via direct file edits, git merges, or external tools writing fields (e.g. a PR tool setting `pr_merged: true` after the ticket was already cancelled).

Unlike the pre-write check in [task-81](../work/task-81.task.md), this check evaluates each ticket's **current state** against all rules where the current status matches `on_transition_to`. If a ticket is currently in a status that violates a rule (given its fields), it surfaces as a health issue.

These violations are `fixable: false` — they require human resolution. The health issue `detail` field should name the ticket slug, the violated rule code, and what needs to change.

## Acceptance Criteria

- [ ] `check_workflow_rules` iterates all tickets on current branch and evaluates each
- [ ] Health issues created for any ticket whose current state violates a rule
- [ ] Violation appears in `ticketry fix` output table with `manual` fix label
- [ ] Issue `detail` includes: slug, rule code, rule message, suggested remediation
- [ ] Surfaced in MCP responses and CLI footer via the existing `run_checks` path
- [ ] No duplicate issues when multiple rules fire on the same ticket
- [ ] Performance: does not re-read ticket files; uses DB-indexed fields
