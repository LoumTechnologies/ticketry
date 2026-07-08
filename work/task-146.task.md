---
id: 7947b2a5-20f4-4930-a979-b916a7b9de52
slug: task-146
status: todo
title: MCP list_tickets omits dedup_by_branch — same ticket returned multiple times with contradictory statuses
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.773036Z
updated_at: 2026-07-08T19:23:44.425512Z
preferred-model: haiku
---

**Severity: medium-high. Verdict: CONFIRMED (reproduced).**

CLI `list` applies `dedup_by_branch` after `retain_live_branch_tickets`;
MCP `list_tickets` does not. A ticket committed on `main` (todo) and live
branch `feature` (in-progress) shows once in `ticketry list` but twice in
MCP output — an agent cannot tell which status is the current branch's truth.

**Where:** `crates/ticketry-mcp/src/handlers/list_tickets.rs:46`.
