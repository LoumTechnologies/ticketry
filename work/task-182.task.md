---
id: 418d4003-ddc9-40a0-b89d-79802090c203
slug: task-182
status: todo
title: open_db silently discards reindex failures — CLI serves stale index with no warning (MCP warns loudly)
relations:
  contains:
  - 3a1d12f3-58ad-4d84-b875-9617057dde9b
created_at: 2026-07-10T01:39:17.478819Z
updated_at: 2026-07-10T03:15:44.621701Z
preferred-model: haiku
---

**Severity: medium (silent staleness). Verdict: CONFIRMED.**

`open_db_inner` runs `let _ = reindex_branch(...)`. When the DB is
locked (e.g. `ticketry ui` running) or the reindex fails, every CLI
command silently operates on stale data. MCP's dispatch captures the
same failure and appends a "REINDEX FAILED … run `ticketry index`"
warning; the CLI should print the same hint to stderr.

**Where:** `crates/ticketry-cli/src/commands/mod.rs:123` vs
`crates/ticketry-mcp/src/dispatch.rs:18-26`.
