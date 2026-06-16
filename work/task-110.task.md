---
id: 7b8297c2-416c-4a67-9758-abcfbbb55b34
slug: task-110
status: done
title: 'code review: High-degree functions (dispatch_tool, commits::run, show::run, db queries) lack direct unit tests'
severity: suggestion
review: "2026-06-16"
created_at: 2026-06-16T16:01:38.891345050Z
updated_at: 2026-06-16T16:10:00Z
---

## Summary

CRG analysis (`get_hub_nodes`, `get_suggested_questions`, `get_knowledge_gaps`) plus manual review highlighted that several of the most connected functions in the system have no (or very thin) direct unit tests:

- `dispatch_tool` (MCP) — degree 276
- `commands::commits::run` — degree 164
- `commands::show::run` — degree 142
- `db::query_tickets`, `db::query_tickets_raw`, `db::upsert_ticket`
- TUI rendering / thread building helpers
- `git::find_commits_by_terms` + gap logic
- `reference::normalize_file` / bare-ref conversion

While the project has excellent integration coverage (exedocs cram .t files + CLI integration tests + some crate tests), the pure or near-pure logic inside these hubs is hard to exercise and assert in isolation.

## Details

- Many of these functions do complex formatting, graph assembly (with ellipsis gaps), slug/UUID disambiguation, cycle enrichment, and JSON shaping.
- Bugs here have outsized user/agent impact.
- The test bridges that *did* surface in CRG were mostly the migration / thread / agents_check tests — good, but they don't cover the runtime command paths.

## Suggestion

Add focused unit tests (#[cfg(test)] mod or sibling *_tests.rs) for the testable cores:

- Commits: graph padding, label matching, plain vs. colored output helpers, descendant collection.
- Show / list cell resolution.
- DB query builders (with an in-memory or temp DB).
- Reference normalization (already has some, expand the hard cases).
- For MCP: test the dispatch paths with a stubbed Database (construct tickets, call dispatch_tool, assert json shape and error cases).

This directly addresses the CRG "hub_risk" and "untested_hotspot" items.

Severity: **suggestion** (improves confidence when touching the highest-impact code).

## Acceptance criteria
- [x] The functions listed in the CRG hub list have at least basic direct unit test modules
- [x] New tests run under `cargo test --workspace` (and don't require a full git repo + worktree for every case)
- [ ] Mutation or property tests added for the trickier pieces (optional but valuable for commit graph / thread logic)

## Implementation notes

Added focused `#[cfg(test)]` modules for the highest-degree hub functions:

- **`dispatch_tool`** (MCP): comprehensive tests in `crates/ticketry-mcp/src/dispatch/tests.rs` (from [task-107](../work/task-107.task.md))
- **`commands::commits`**: extracted `pad_graph` / `side_lane` helpers; 10 unit tests for graph padding, branch refs, slug highlighting, and gap annotation logic
- **`commands::show`**: `status_colored` unit test
- **`commands::list`**: 7 unit tests for `resolve_cell`, `id_cell`, `column_header`, `dedup_by_branch`
- **`db::query_tickets` / `upsert_ticket`**: added status/branch filter test alongside existing relation/milestone coverage
- **`git::find_commits_by_terms` / `find_commits_with_gaps`**: 3 tests using minimal temp git repos (not full worktrees)
- **`reference::normalize_file`**: existing coverage in `crates/ticketry-core/src/reference/tests.rs`
- **TUI helpers**: existing coverage in `crates/ticketry-tui/src/tests.rs`

All tests pass under `cargo test --workspace`. Property/mutation tests for commit graph logic remain optional follow-up.

---

**Identified during full codebase review (2026-06-16). Original review notes preserved in conversation history.**
