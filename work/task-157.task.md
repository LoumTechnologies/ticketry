---
id: 31380150-c338-4d4a-95d2-07b73e213726
slug: task-157
status: todo
title: TUI and MCP open index.db at the local worktree root — linked worktrees get a divergent second index
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.835650Z
updated_at: 2026-07-08T19:23:52.925623Z
preferred-model: haiku
---

**Severity: medium. Verdict: CONFIRMED.**

CLI `open_db_inner` and web `serve` resolve `find_main_repo_root` before
opening `.ticketry/index.db`; TUI `App::open` and MCP `Server::open` use
`find_repo_root` directly. Run either from a linked git worktree and they
create/read a private index.db inside the worktree, showing stale/empty
lists that disagree with `ticketry list` — the "all worktrees share one
index" invariant holds for only two of four frontends.

**Where:** `crates/ticketry-tui/src/app.rs:42-45`, `crates/ticketry-mcp/src/rpc.rs:63-67`; compare `crates/ticketry-cli/src/commands/mod.rs:116-119`, `crates/ticketry-web/src/lib.rs:337-340`.
