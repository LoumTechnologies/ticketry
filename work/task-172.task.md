---
id: 93e36cad-cc81-4a8f-88ae-c8329008f375
slug: task-172
status: todo
title: init_repo test helper copy-pasted into 12 integration test files (already drifted)
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.932819Z
updated_at: 2026-07-08T19:23:28.957161Z
preferred-model: sonnet
---

**Severity: cleanup (tests). Finder: reuse.**

`git init -b main` + inline `.ticketry.toml` is duplicated across 12 test
files; builtin_type/decision copies configure doc_prefix/decision_prefix
while others don't, so a config-schema change means editing 12 blocks and a
test cloned from the wrong template exercises the wrong config. Move to a
shared tests/common helper (pattern already exists in
`crates/ticketry-mcp/src/test_helpers.rs`).

**Where:** `crates/ticketry-cli/tests/body_input_tests.rs:10` (and 11 siblings).
