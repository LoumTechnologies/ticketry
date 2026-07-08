---
id: 510d3a4f-9d4b-4965-b190-4af664f10d24
slug: task-134
status: todo
title: Gate health-check diagnostics (BARE_TICKET_REFS, MILESTONE_MIGRATION, etc.) behind a flag or session dedup
relations:
  contains:
  - 9d4760da-d89e-40da-b560-b25761afa510
created_at: 2026-07-01T23:50:31.202288983Z
updated_at: 2026-07-08T19:21:30.298280Z
preferred-model: sonnet
---

## Problem

Diagnostic warnings like BARE_TICKET_REFS and MILESTONE_MIGRATION
currently print on nearly every command invocation, regardless of
whether the command touched the affected data. In a session doing
several small edits, the same warnings repeated on almost every
call, drowning out output relevant to the actual command (e.g.
`edit`, `field`).

## Expected behavior

These checks are useful as a `ticketry doctor`-style report, but
noisy as an unconditional side effect of unrelated writes.

## Acceptance criteria

- Diagnostics are either: (a) only shown once per session/process,
  or (b) gated behind an opt-in flag (e.g. `--diagnostics`) with a
  dedicated `ticketry doctor` command replacing the always-on
  behavior, or (c) only fire when relevant to the command being run.
- Pick one approach and document the rationale + resulting behavior
  in AGENTS.md and/or --help text.
- Existing STALE_FETCH-style warnings behavior should be considered
  for consistency (this repo's own sessions show that warning
  printing on nearly every command too).
