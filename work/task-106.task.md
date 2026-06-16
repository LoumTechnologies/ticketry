---
id: 0297be4f-d739-42ed-b03f-d845308c4977
slug: task-106
status: done
title: 'code review: status is stringly-typed; custom statuses do not integrate with next/blocked/unblocked/auto-close'
created_at: 2026-06-16T15:59:52.141026702Z
updated_at: 2026-06-16T16:10:00Z
review: 2026-06-16
severity: suggestion
---

## Summary

`Ticket` / `Frontmatter` store `status: String`. Config supports custom statuses (and per-`[[ticket_types]]` lists) via `StatusConfig`, and `Config::is_valid_status` exists. However, all the important derived behaviors hard-code literal sets:

- `db.rs`: `query_unblocked` / `query_blocked` use `IN ('draft','todo','in-progress','blocked')` and `NOT IN ('done','archived')`
- Auto-close logic for parents/milestones checks `== "done"` or `== "archived"`
- Health checks, workflow rules/automations, and various guards have similar literals.

Adding a new status (e.g. "review", "cancelled") will not automatically make tickets with that status participate in "next", blocking calculations, or roll-ups.

## Details

- Core columns and filter logic treat status as opaque text.
- The unblocked/blocked queries and the "parents_to_auto_close" / "milestones_to_auto_close" collectors are the main consumers.
- `check_status_conflicts` and workflow evaluation are the only places that are more config-aware today.

## Suggestion

Introduce a small validated `Status` type (or at least a `Config`-backed predicate module) that knows:

- Which statuses are "pending/active" (affect blocking)
- Which are "terminal" (done, archived, cancelled, ...)
- Per-type overrides if the config grows that way.

Make `query_unblocked`, `query_blocked`, auto-close collectors, etc. ask the Config (or a derived `WorkflowContext`) instead of using string literals.

Update health + validation to be the source of truth for the full set.

This is a refactor but prevents a whole class of "I added a status and nothing works" bugs.

Severity: **suggestion** (architectural debt / inconsistency with the otherwise very configurable ticket type system).

## Acceptance criteria
- [x] No hard-coded status literal sets in query / auto-close / health paths (or they are derived from loaded Config)
- [x] `ticketry list next` / `blocked` / parent auto-close respect custom statuses defined in .ticketry.toml
- [x] Existing default statuses continue to behave identically

Implemented by adding `[statuses] terminal = [...]` (with legacy fallback), `Config::terminal_statuses()` / `is_terminal_status()`, threading `&Config` through the DB query/collect helpers and the workflow automation runner, generalising the IN/NOT-IN and "all closed" predicates, and removing the `== "done"` guard on automation firing so custom statuses participate fully. All tests pass; default behaviour for pre-existing statuses is unchanged.

---

**Identified during full codebase review (2026-06-16). Original review notes preserved in conversation history.**
