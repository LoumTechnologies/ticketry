---
id: 0088cde4-0dcd-4e51-b711-40c77251f4dc
slug: task-124
status: todo
title: Error on -f filter against unknown/relational fields
relations:
  contains:
  - dc58e10a-68a6-4e9f-b264-edf3e8b3a8db
created_at: 2026-06-23T13:33:50.975357Z
updated_at: 2026-06-23T13:33:50.975357Z
---


## Context

`ticketry list -f milestone=milestone-2` returns "No tickets found" instead of
erroring — `milestone` is a relation, not a custom field, and the right flag is
`-m`. Silent-empty is indistinguishable from "no matches" and sent an agent
debugging a non-problem. For an agent-facing tool, silent-empty is worse than an
error.

## Approach

When `-f key=value` names a key that is neither a known custom field on any
ticket nor a recognised column, error with a clear message that names the key
and suggests the relational flag where applicable (e.g. "`milestone` is a
relation; use `-m`").

## Acceptance

- `ticketry list -f milestone=x` exits non-zero with an actionable message.
- `-f` on a genuinely-present custom field still filters as today.
