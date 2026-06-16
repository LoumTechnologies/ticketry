---
id: 7923bd6c-44f1-447f-9cc6-2c302c4c6695
slug: task-84
status: done
title: Design [[workflow.automations]] DSL schema in .ticketry.toml
assignee: Marcus Thorne
relations:
  contains:
  - bfd667cd-da36-40d4-aeb8-b8565123d482
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: opus
---

Define the TOML schema for `[[workflow.automations]]` entries. Automations are reactive: they fire after a mutation succeeds and perform a follow-on action. Unlike rules (which block), automations extend the mutation.

Each automation has: `code`, `when` (event trigger), optional `condition` (filter), and `then` (action). The `when` vocabulary reuses and extends the rules condition vocabulary with event-specific forms:

**Trigger shapes (`when`):**
- `{ status_becomes = "done" }` — status transition
- `{ field = "x", becomes = <value> }` — field set to value
- `{ field = "x", becomes_present = true }` — field goes from absent to present

**Condition shapes (optional filter, same vocab as rules):**
- `{ status = "todo" }`, `{ field = "x", eq = <value> }`, etc.

**Action shapes (`then`):**
- `{ set_status = "done" }` — on the current ticket
- `{ set_field = "x", value = <v> }` — on the current ticket
- `{ on = "parent", set_status = "done" }` — on the parent ticket
- `{ on = "dependents", set_status = "todo" }` — on all tickets depending on this one
- `{ on = "relation_sources", relation = "contains", set_status = "done" }` — on milestone-like containers

The `on` target shapes must cover all current hardcoded auto-derive behaviors so they can be moved to default config ([task-86](../work/task-86.task.md)).

## Acceptance Criteria

- [ ] TOML schema documented with examples for all trigger, condition, and action shapes
- [ ] Schema is parseable into an `Automation` struct in `ticketry-core::config`
- [ ] `when`, `condition`, and `then` are all validated at config-load time
- [ ] `on` target vocabulary covers: current ticket, parent, dependents, relation sources
- [ ] Schema is expressive enough to encode: auto-close parent, auto-close milestone, unblock dependents on done
- [ ] Design doc at `docs/workflow-automations.md`
