---
id: a28905e5-58d1-4445-a734-39b0ead8f179
slug: task-194
status: done
title: 'Harden CI: pin lint toolchain, lint all targets, check install scripts'
created_at: 2026-08-11T15:00:58.827846278Z
updated_at: 2026-08-11T15:01:18.365325148Z
---

CI ran lints on `dtolnay/rust-toolchain@stable`, which floats. Every Rust
release ships new clippy lints, so `-D warnings` turns red on PRs that changed
nothing related — exactly the failure that left master red for 27 of its last
30 runs. Lints now pin to an explicit `LINT_TOOLCHAIN`, bumped deliberately.
Build and test stay on `stable` so real toolchain regressions still surface.

Also:

- Clippy runs with `--all-targets`. The old command skipped test targets, where
  six lint violations had accumulated unnoticed.
- A new `install-scripts` job shellchecks `install.sh` and parses `install.ps1`.
  For a public repo the installers are the front door, and a syntax error in one
  is a broken first impression that no other job would catch.
- `concurrency` cancels superseded in-flight PR runs.
- `workflow_dispatch` allows manual re-runs.
- Explicit `permissions: contents: read`.

Note: the Release workflow still runs on every push to master regardless of
whether CI passed. Gating it on a green CI run is a follow-up.
