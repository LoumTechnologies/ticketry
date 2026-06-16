---
id: 08c07031-092c-46e0-b3c5-26ad9dc11e5e
slug: task-99
status: in-progress
title: Body heading validation rules per ticket type (configurable severity)
assignee: Silas Brooks
preferred-model: sonnet
depends_on:
- 332ed835-4f05-46da-83e2-33460033bb57
milestones:
- 4f2c328b-9b05-4d67-a8a4-b144bf4e8d7d
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-15T00:00:00.000000Z
---

Add optional `[[ticket_types.body_rules]]` entries to the ticket type config schema (extending [task-90](../work/task-90.task.md)'s design). Each entry specifies a required Markdown heading and a severity.

```toml
[[ticket_types.body_rules]]
type = "required_heading"
heading = "Goals"
level = 2
severity = "warning"
```

Validation uses a proper Markdown parser (not line-by-line string matching) so headings inside fenced code blocks do not count.

Enforcement points:
1. **Pre-write** in `ticketry new` and `ticketry edit` — emit warning or error per rule severity
2. **Health check** `check_body_rules` — scans ticket bodies on current branch

`ticketry fix` surfaces violations as `manual` (not auto-fixable — adding a section requires human content).

## Acceptance Criteria

- [x] `[[ticket_types.body_rules]]` with `type = "required_heading"` parses correctly
- [x] Heading detection uses a Markdown parser; code-block headings are excluded
- [x] `severity = "error"` blocks `ticketry new`/`edit`; `"warning"` allows but warns
- [x] Health check finds all body-rule violations across current branch
- [x] Violations in `ticketry fix` are labeled `manual`
- [x] No `body_rules` configured → no body parsing, no overhead
- [x] Heading match is case-insensitive

## Log

### 2026-06-15 — Silas Brooks (agent session ad8f5fcf)

**Implementation complete. Two commits on branch `worktree-agent-ad8f5fcf28d001685`.**

**Commit 1 (418e02d) — config schema + markdown parser:**
- Added `pulldown-cmark = "0.12"` to workspace `[workspace.dependencies]` and
  `crates/ticketry-core/Cargo.toml`.
- Added `BodyRule` struct and `BodyRuleType` enum in `config.rs` in a clearly
  delimited `// task-99` block. Added `body_rules: Vec<BodyRule>` field to
  `TicketTypeConfig` with `#[serde(default, skip_serializing_if)]` — backward
  compatible with `deny_unknown_fields` because the field has a default.
- New `crates/ticketry-core/src/markdown.rs`: `extract_headings` uses
  `pulldown-cmark` so headings inside fenced/indented code blocks are excluded;
  `body_rule_violations` checks a body against a rule slice (case-insensitive
  heading match, exact level match). 10 unit tests included.
- Exported `BodyRule`, `BodyRuleType`, `body_rule_violations` from `lib.rs`.
- Fixed 4 struct literals in `agents.rs` and `validation.rs` (added
  `body_rules: vec![]`).

**Commit 2 (c193528) — CLI enforcement + health check:**
- `workflow_guard.rs`: added `check_body_rule_violations(ticket, config)` — finds
  the ticket type config, calls `body_rule_violations`, prints
  `error[BODY_RULE]`/`warning[BODY_RULE]` to stderr, returns `true` only for
  `Error`-severity violations.
- `new.rs`: call `check_body_rule_violations` after field schema guard; on error,
  remove the file and `bail!`.
- `edit.rs`: call `check_body_rule_violations` alongside existing guards; sets
  `has_error = true` on error.
- `health.rs`: added `check_body_rules` function at end of checks section (after
  `check_hierarchy_rules`); registered with a single new line in `run_checks`.
  Fast-path: skips all parsing when no type has `body_rules`. Severity mapped:
  `ConfigSeverity::Error → Severity::Error`, `Warn → Severity::Warning`.
  `fixable = false` (code `"BODY_RULE_VIOLATION"`).

**Checks run:**
- `cargo build --workspace` — clean
- `cargo test --workspace` — 110+ tests, all pass (including 10 new markdown tests)
- `cargo clippy --workspace -- -D warnings` — clean
- `cargo fmt --all -- --check` — exit 0

**Smoke test transcript (throwaway temp repo):**

Test 1 — error blocks creation:
```
$ ticketry new "Test feature" --type feature
error[BODY_RULE]: ticket 'feat-1' is missing required ## heading 'Goals' (level 2)
  → fix: add a 'Goals' heading at level 2 to the ticket body
warning[BODY_RULE]: ticket 'feat-1' is missing required ## heading 'Background' (level 2)
Error: Body rule violation(s) blocked ticket creation.
Exit code: 1
```

Test 2 — warning-only rule allows creation:
```
$ ticketry new "Warn test feature" --type feature
warning[BODY_RULE]: ticket 'feat-1' is missing required ## heading 'Goals' (level 2)
Created feat-1 (e61c16a4-...) — work/feat-1.task.md
Exit code: 0
```

Test 3 — heading inside fenced code block does NOT satisfy rule (ticketry fix output):
```
Ticket body had:
  ```markdown
  ## Goals
  This is inside a fenced code block and should NOT count.
  ```

ticketry fix reported:
  error  BODY_RULE_VIOLATION  feat-2: missing required heading 'Goals' (level 2)  manual
  (fenced-code heading correctly ignored by pulldown-cmark parser)
```

Test 4 — ticketry fix labels violations `manual`:
```
4 issue(s) require manual resolution (run with --details).
```
All violations have fix=manual as expected.
