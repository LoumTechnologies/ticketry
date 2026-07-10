---
id: 0d951b59-e5ab-43f2-bd43-8da7ee21f32a
slug: task-166
status: todo
title: 'Pre-write validation split across crates: CLI workflow_guard duplicates (and diverges from) core; MCP/web skip it entirely'
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.896791Z
updated_at: 2026-07-10T11:00:24.029421Z
preferred-model: fable
---

**Severity: correctness-adjacent cleanup. Finder: simplification + altitude.**

CLI `ticket_fields` duplicates core `ticket_fields_from_db` and already
disagrees (core includes labels/created_at/updated_at; the CLI copy omits
them) — a workflow rule conditioned on labels is enforced by
`ticketry health` but silently ignored by the pre-write guard on
edit/status/field. The module's own comment says "a future task can
deduplicate". Meanwhile MCP create_ticket and the web create handler write
tickets with no field-schema or body-rule checks at all.

**Fix at the right altitude:** one core pre-write validation entry point
used by every frontend.

**Where:** `crates/ticketry-cli/src/commands/workflow_guard.rs:7-27`, `crates/ticketry-core/src/health/helpers.rs`.
