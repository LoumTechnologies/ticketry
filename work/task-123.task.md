---
id: 049238ee-6b3c-46aa-b1df-2f11ee99b0cd
slug: task-123
status: todo
title: Ship built-in decision/doc types with ADR template
relations:
  contains:
  - dc58e10a-68a6-4e9f-b264-edf3e8b3a8db
created_at: 2026-06-23T13:33:46.416190Z
updated_at: 2026-06-23T13:33:46.416190Z
---


## Context

`ticketry new --type decision` errors with "Valid types: none configured", even
though `decision`/`doc` are natural first-class concepts. During planning an ADR
had to be filed as a plain task cosplaying as a decision record. (In some configs
`decision_prefix`/`doc_prefix` are reserved in `.ticketry.toml`, implying a type
that doesn't exist — the half-state is the bug.)

## Approach

Ship `decision` and `doc` as built-in ticket types (available without explicit
`[[ticket_types]]` config), each with a default template. The decision template
follows ADR shape: `## Context` / `## Options` / `## Decision` / `## Consequences`.
Where a reserved `*_prefix` exists, bind it to the built-in type; otherwise pick
sensible default prefixes.

## Acceptance

- `ticketry new --type decision "t"` succeeds and applies the ADR template.
- `ticketry new --type doc "t"` succeeds with a doc template.
- No reserved-but-unusable prefixes remain.
