---
id: 52b3e945-b0b2-4717-bfcb-2ba1d53f52eb
slug: task-161
status: todo
title: 'Health footer re-does everything after every command: 8+ DB scans, 5 config parses, two full markdown walks'
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.862336Z
updated_at: 2026-07-10T11:00:24.701599Z
preferred-model: fable
---

**Severity: perf. Verdict: CONFIRMED.**

`run_checks` runs 13 checks per non-quiet command: 5 direct full-branch
`query_tickets` scans plus further independent DB scans
(depends_on, conflicts), 4 `Config::load` TOML parses (plus the one open_db
already did but never passes down), and two separate full markdown
walks — `check_bare_ticket_refs` and `check_stale_ticket_links` each do
their own scan+read+normalize of every file even though `normalize_file`
returns both results in one pass. Note `--quiet` skips the computation
entirely (not just printing), which is an undocumented perf escape hatch.

**Fix sketch:** load config + tickets once and pass into checks; single
markdown walk deriving both refs issues; hoist per-line `Regex::new`
(`normalize.rs:240`) into LazyLock and cache slug-alternation regexes on
TicketIndex.

**Where:** `crates/ticketry-core/src/health/mod.rs:92-131`, `crates/ticketry-core/src/health/checks/refs.rs:27,92`, `crates/ticketry-core/src/reference/normalize.rs:240`.
