---
id: 94e76a8c-c8cd-4c6d-9b41-d80ab2cb36f3
slug: task-107
status: todo
title: 'code review: MCP dispatch_tool is a large untested hub with ad-hoc JSON argument handling'
severity: suggestion
review: "2026-06-16"
file: crates/ticketry-mcp/src/main.rs:203
created_at: 2026-06-16T16:00:18.895135385Z
updated_at: 2026-06-16T16:10:00Z
---

## Summary

`dispatch_tool` (the heart of the MCP server) is a single ~537-line `match name { "list_tickets" => { ... args["foo"].as_str().unwrap_or(...) ... json!({...}) }, ... }` function.

It is one of the highest-degree nodes in the entire codebase (CRG degree 276). It has no dedicated unit tests (coverage is only indirect). Argument handling is ad-hoc JSON probing with fallbacks; there is no schema or validation for the tool call payloads defined by the MCP protocol.

## Details

- The function does cross-branch ghost-ticket import, cycle detection, divergent status enrichment, filter construction, and response shaping for every MCP tool.
- Many branches: list modes (all/next/blocked), get_ticket (uuid vs slug vs ambiguous vs ghost), etc.
- Errors are turned into bail! or json responses inconsistently in places.
- CRG and knowledge-gap analysis both flagged this as a priority untested hotspot / hub risk.

## Suggestion

- Extract per-tool request structs (or use a small schema/validation layer) so bad calls fail fast with clear messages instead of surprising defaults or later panics.
- Split the giant match into focused handlers (or at least pure builder functions for the responses).
- Add unit tests that construct a fake Server/db and exercise the main happy and error paths for each tool name (especially list_variants and get_ticket cross-branch cases).
- Consider sharing more code with the CLI command implementations so the MCP surface isn't a parallel universe.

Severity: **suggestion** (maintainability + reliability risk on the primary agent/MCP interface).

## Acceptance criteria
- [ ] `dispatch_tool` (or its replacement) has < 100 LOC of orchestration
- [ ] Tool argument schemas are explicit and validated on entry
- [ ] Direct tests cover the major code paths and error cases (no reliance on full end-to-end only)

---

**Identified during full codebase review (2026-06-16). Original review notes preserved in conversation history.**
