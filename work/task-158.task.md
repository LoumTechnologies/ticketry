---
id: 773e8998-4897-4985-9475-4ddcb18a44bc
slug: task-158
status: todo
title: MCP board tool never resolves milestone slugs — slug filter silently returns empty columns
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.842614Z
updated_at: 2026-07-08T19:24:01.330430Z
preferred-model: haiku
---

**Severity: medium. Verdict: high-confidence (finder-verified).**

`handle_board` passes the raw milestone argument straight into
`TicketFilter.milestone_id` instead of calling `resolve_milestone_optional`
as `handle_list_tickets` does — even though the tool schema advertises
"Filter by milestone (slug or UUID)". A slug yields silently empty columns:
the same silent-empty-filter class [task-128](../work/task-128.task.md) fixed on the CLI side.

**Where:** `crates/ticketry-mcp/src/handlers/board.rs:13`; compare `crates/ticketry-mcp/src/handlers/list_tickets.rs:11`, `crates/ticketry-mcp/src/tools.rs:71,206`.
