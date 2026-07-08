---
id: b3e97a93-b0fe-4607-8ae0-079510c57db9
slug: task-138
status: todo
title: 'MCP create_ticket skips all CLI validation: overwrites existing files, unrestricted path, invalid status'
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.730363Z
updated_at: 2026-07-08T19:19:33.578953Z
preferred-model: opus
---

**Severity: critical (data destruction). Verdict: CONFIRMED (reproduced).**

MCP `create_ticket` performs none of the checks CLI `new` does:
no `file_path.exists()` guard, no status validation, no restriction on the
user-supplied `path` argument (accepts any absolute path outside the repo).

**Failure scenario (reproduced):** `create_ticket {"title":"clobber","path":"work/task-1.task.md"}`
silently replaced an existing ticket's file content — original ticket destroyed.
`create_ticket {"status":"bogus-status"}` wrote undefined status frontmatter.

**Where:** `crates/ticketry-mcp/src/handlers/create_ticket.rs:108` (compare `crates/ticketry-cli/src/commands/new.rs:77`).
