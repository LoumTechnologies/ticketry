---
id: 32bed85c-6cc0-4eed-bebf-355de3b76bbe
slug: task-85
status: done
title: Implement automation evaluator and executor in ticketry-core
assignee: Dr. Elysia Vance
relations:
  contains:
  - bfd667cd-da36-40d4-aeb8-b8565123d482
depends_on:
- 7923bd6c-44f1-447f-9cc6-2c302c4c6695
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: sonnet
---

Implement `ticketry_core::workflow::fire_automations(ticket, event, automations, db, repo_root, branch) -> Result<Vec<AutomationEffect>>` in `workflow.rs`.

Unlike the rule evaluator, the executor needs DB access to resolve `on = "parent"` and `on = "dependents"` targets. It returns a list of `AutomationEffect` (target ticket ID + action) rather than applying changes directly — the caller (mutation command) applies effects and prints them. This keeps the executor testable and the output controllable.

`AutomationEffect` carries: `target_id`, `action` (SetStatus / SetField), `automation_code`. The caller prints each effect as: `  ↳ <slug>: <action> (auto: <code>)`.

Automations fire in declaration order. If an automation's action triggers another automation (chain), fire the chain up to a depth limit (3) to prevent infinite loops without erroring on legitimate cascades (e.g., task done → parent done → milestone done).

## Acceptance Criteria

- [ ] `fire_automations` returns effects without applying them
- [ ] `when` trigger matching is correct for all three trigger shapes
- [ ] `condition` filter correctly gates automation on optional field state
- [ ] `on = "parent"` resolves via `parent_id` DB lookup
- [ ] `on = "dependents"` resolves all tickets with this ticket in their `depends_on`
- [ ] `on = "relation_sources"` resolves via the generalized relations table (stub OK if [task-94](../work/task-94.task.md) not yet done)
- [ ] Chained automations fire up to depth 3, then stop without error
- [ ] Unit tests cover: trigger match, trigger miss, condition filter, chain depth limit
