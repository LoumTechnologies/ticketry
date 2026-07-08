---
id: d7cb27e3-7dc9-4020-a125-4ce9b2a65360
slug: task-133
status: todo
title: Add a patch/update mode to ticketry plan apply
relations:
  contains:
  - 9d4760da-d89e-40da-b560-b25761afa510
depends_on:
- da9c6450-661e-416d-978d-5de928a816cb
created_at: 2026-07-01T23:50:31.180939266Z
updated_at: 2026-07-08T19:19:25.013458Z
preferred-model: opus
---

## Problem

`ticketry plan apply` is create-only. When a plan needs a small
correction after the initial apply (rename a ticket, adjust a
dependency, tweak a body), there's no equivalent bulk mechanism —
you drop back to per-ticket `edit` calls, losing the atomicity and
alias-based ergonomics that made `plan apply` useful in the first
place.

## Expected behavior

Something like `ticketry plan apply --patch <plan.yaml>` (exact
flag name TBD) that reconciles an existing milestone's tickets
against a plan file: updates matching tickets (matched by alias or
slug), leaves the rest untouched, and applies changes atomically
like the create path already does.

## Acceptance criteria

- A patch/update plan file can reference existing tickets (by slug
  or a stable alias) and update title/body/depends_on on them.
- Validation (unique aliases, known deps, acyclic) runs before any
  write, same guarantee as the create path.
- A failure leaves no partial changes on disk.
- Documented alongside the existing `plan apply` create workflow
  in AGENTS.md.
