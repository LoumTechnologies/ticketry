---
id: 4959752f-529c-4987-9e6f-9d87e108ed63
slug: task-79
status: done
title: Design [[workflow.rules]] DSL schema in .ticketry.toml
assignee: Marcus Thorne
relations:
  contains:
  - bbdd2573-5a4b-430e-bc39-1d84b95be2af
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: opus
---

Define the TOML schema for `[[workflow.rules]]` entries in `.ticketry.toml`. Rules are declarative transition guards: they block a status or field change when their conditions are not met. The schema must cover all stated use cases without requiring Rust changes to add new rules.

Three rule shapes to support:

1. **Transition guard** — block entering a status unless a field condition holds
2. **Field precondition** — require multiple fields simultaneously (AND logic)
3. **Permanent state guard** — block a transition if a historical field is set

Each rule has: `code` (machine-readable, used in health check output and AGENTS.md), `on_transition_to` (target status), `require` or `require_all` or `forbid_if` (condition), `message` (user-facing error), and optional `severity` (default `error`).

Condition vocabulary:
- `{ field = "x", present = true }` — field is non-null/non-empty
- `{ field = "x", eq = <value> }` — exact match
- `{ field = "x", one_of = ["a", "b"] }` — set membership
- `{ field = "x", becomes = <value> }` — for automation triggers (shared vocab)

## Acceptance Criteria

- [ ] TOML schema documented with examples for all three rule shapes
- [ ] Schema is parseable into a `WorkflowRule` struct in `ticketry-core::config`
- [ ] `require`, `require_all` (vec), and `forbid_if` are mutually exclusive per rule entry
- [ ] Unknown fields in a rule entry produce a config load error, not silent ignore
- [ ] Schema is expressive enough for: reviewer allowlist, tested-before-merge, no-cancel-after-merge
- [ ] Design doc committed to `docs/workflow-rules.md` covering the full vocabulary
