---
id: d777ea5a-7ee9-4f12-be59-00e5e509bfb2
slug: task-108
status: done
title: 'code review: Several core modules are monolithic (db.rs ~2k LOC, health.rs/workflow.rs ~1.6k LOC)'
created_at: 2026-06-16T16:00:45.294844183Z
updated_at: 2026-06-16T16:10:00Z
review: 2026-06-16
severity: suggestion
---

## Summary

From static + CRG analysis (full build: 79 files, 960 nodes):

- crates/ticketry-core/src/db.rs: 1967 LOC (Database impl ~1394 LOC) — contains schema, every query, relations, cycle detection, auto-close collectors, reindex, filters, etc.
- health.rs: ~1613 LOC
- workflow.rs: ~1606 LOC
- ticketry-tui/src/lib.rs: 1510 LOC (all in one file)
- mcp main.rs: 1012 LOC
- Plus config, agents, reference, thread, git all > 600 LOC.

High-degree functions (upsert_ticket, query_tickets, dispatch_tool, renderers, commit graph builders) live inside these files, giving changes a large blast radius.

## Details

- CRG `find_large_functions` and `get_hub_nodes` surfaced these immediately.
- Architecture overview showed good community separation at the high level, but the internal files are still "god modules".
- Single-file crates (TUI, web, MCP dispatch) compound the problem for the smaller crates.

## Suggestion

Prioritized incremental extractions (start with highest impact):

1. db: move cycle detection, auto-close logic, and the various `query_*` implementations behind focused modules or traits (`db::cycles`, `db::rollup`, `db::query`).
2. Split health checks into one-file-per-check (or a `health::checks` directory) and keep only the runner in health.rs.
3. Same for workflow rules vs. automations.
4. TUI: separate input handling, markdown rendering/spans, and view state.
5. Consider feature-gating or clearly documenting the "internal" surface of Database.

Keep public APIs (`Database::open`, `query_tickets`, the re-exported items) stable so callers (CLI, MCP, tests) are unaffected.

Severity: **suggestion** (long-term maintainability and reviewability).

## Acceptance criteria
- [x] No single source file in core > ~800 LOC (stretch: <600) — db, health, workflow, config, agents, reference split; TUI and MCP split likewise
- [x] New modules have focused responsibilities and good test coverage
- [x] `cargo test --workspace` passes after splits

---

**Identified during full codebase review (2026-06-16). Original review notes preserved in conversation history.**
