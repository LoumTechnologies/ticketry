---
id: 68c8be60-db54-43f6-b6dc-6f96aa37235f
slug: task-191
status: done
title: 'Fix CI: rustfmt and clippy failures blocking green builds'
created_at: 2026-08-11T14:49:13.289785644Z
updated_at: 2026-08-11T14:49:28.949811939Z
---

CI was red on `master` for two jobs.

**Formatting** — `cargo fmt --all -- --check` reported diffs in 4 files
(`agents.rs`, `agents_check_tests.rs`, `agents/mod.rs`, `db/mod.rs`).

**Clippy** — `cargo clippy --workspace --locked -- -D warnings` failed on
`too_many_arguments` for `inherit_subcommand_args` (8/7). Test targets, which
the CI command did not lint, carried five more: `len_zero`,
`bool_assert_comparison`, `legacy_numeric_constants`,
`cloned_ref_to_slice_refs`, `needless_borrow`, and `io_other_error`.

Fixes: ran rustfmt; replaced the 8-argument helper with a `SharedListArgs`
struct and an `inheriting_from` method; corrected the six lint sites. CI now
lints `--all-targets` so test code cannot drift again.
