---
id: 501e14bb-e272-4a83-a716-393fd924b7cc
slug: task-170
status: todo
title: --json is per-command opt-in plumbing; status/set/note/decision/doc/archive/move have no machine output
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.920265Z
updated_at: 2026-07-08T19:21:22.603902Z
preferred-model: opus
---

**Severity: cleanup/agent-ergonomics. Finder: altitude.**

Each command re-decides whether machine output exists (`status` grew
--plain but no --json; several commands have neither), so agents must
scrape prose from exactly the commands AGENTS.md tells them not to scrape.
Consider a global output-mode abstraction so new commands get --json for free.

**Where:** `crates/ticketry-cli/src/commands/status.rs:12` (and siblings).
