---
id: 2a48a800-5082-4381-9984-ed73985b74de
slug: task-80
status: done
title: Implement rule evaluator in ticketry-core
assignee: Dr. Elysia Vance
relations:
  contains:
  - bbdd2573-5a4b-430e-bc39-1d84b95be2af
depends_on:
- 4959752f-529c-4987-9e6f-9d87e108ed63
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: opus
---

Implement `ticketry_core::workflow::evaluate_rules(ticket, proposed_change, rules) -> Vec<RuleViolation>` in a new `workflow.rs` module. This is the evaluation kernel shared by mutation commands (pre-write) and health checks (post-hoc).

`ProposedChange` is an enum: `StatusTransition { from, to }` and `FieldSet { name, value }`. This scopes `on_transition_to` rules correctly to status changes only.

`RuleViolation` carries: `code`, `message`, `severity`. All violations are `fixable: false` — they require human action.

The evaluator must be a pure function: no I/O, no DB access. All context (ticket fields, proposed change, rule list) is passed in. Unknown condition shapes must be caught at config-load time, not silently pass or fail at evaluation time.

## Acceptance Criteria

- [ ] `evaluate_rules` is a pure function with no I/O or DB access
- [ ] Returns all matching violations, not just the first
- [ ] `ProposedChange::StatusTransition` only triggers `on_transition_to` rules
- [ ] All condition shapes (`require`, `require_all`, `forbid_if`) evaluate correctly
- [ ] `one_of` membership check is case-insensitive for string fields
- [ ] Unit tests cover: rule match, rule miss, multiple violations, empty rule list, unknown field (no-op)
- [ ] Zero-violation path performs no heap allocation beyond the empty Vec
