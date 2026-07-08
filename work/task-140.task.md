---
id: 6708abf6-5cbf-4da0-b100-4996fe6867dd
slug: task-140
status: todo
title: MCP index tool stamps current working tree into every branch label, corrupting cross-branch index
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.740211Z
updated_at: 2026-07-08T19:19:49.060047Z
preferred-model: opus
---

**Severity: critical (persistent index corruption). Verdict: CONFIRMED.**

The MCP `index` handler loops over every local branch calling
`db.reindex_branch(repo_root, b)`, but `do_reindex` always scans the
working tree (`scan_repo`) and stamps files with the passed branch label —
so the current checkout's tickets are written under every other branch's name.
The CLI instead reads other branches from git objects
(`read_ticket_files_from_branch`, `sync.rs:65`).

**Aggravation:** `reindex_branch` never updates the tip cache, so a later
`ticketry index` takes the incremental skip path and the corruption persists
until `--full` or a tip move.

**Where:** `crates/ticketry-mcp/src/handlers/index.rs:10-13`, `crates/ticketry-core/src/db/reindex.rs:33`, `crates/ticketry-cli/src/commands/sync.rs:29-43`.
