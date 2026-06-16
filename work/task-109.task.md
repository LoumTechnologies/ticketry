---
id: 5be1f180-a8df-4dd0-9d86-dd7a939f91f1
slug: task-109
status: done
title: 'code review: Minor issues (unstable rustfmt options, fmt drift on check, log timestamps are emit-time)'
severity: nit
review: "2026-06-16"
created_at: 2026-06-16T16:01:12.147773828Z
updated_at: 2026-06-16T17:00:00Z
---

## Summary

Low-severity polish items found during `just check`, log implementation review, and general hygiene pass.

## Issues

1. **rustfmt.toml** requests unstable features:
   ```toml
   imports_granularity = Crate
   group_imports = StdExternalCrate
   ```
   These produce warnings on stable Rust (`cargo fmt -- --check`).

2. **Formatting drift**: `just check` (after clippy passed clean) reports diffs in:
   - crates/ticketry-cli/src/cli.rs
   - crates/ticketry-cli/src/commands/automations.rs

3. **Logging**: `XmlLogLayer` in `ticketry_core::log` uses `chrono::Utc::now()` at *emission* time for the `ts` attribute rather than any event timestamp provided by tracing. For most CLI usage this is negligible, but not strictly correct.

4. **XML logging itself** is otherwise excellent and correctly satisfies the CLAUDE.md requirement ("Always make application logs use xml instead of JSON...").

## Suggestion

- Guard the unstable options with a comment or move them to a "nightly-rustfmt.toml" + wrapper, or remove if not essential.
- Run `just fmt` (or `cargo fmt --all`) and commit the result.
- If a real event time is desirable in future, capture it via a tracing field or layer timing; otherwise add a short comment explaining the choice.
- Severity: **nit** (style + minor correctness).

## Acceptance criteria
- [x] `just check` passes with zero output (clean fmt + clippy -D warnings)
- [x] No warnings from `cargo fmt` on stable
- [x] Log ts comment documents the current behavior (or it is improved)

---

**Identified during full codebase review (2026-06-16). Original review notes preserved in conversation history.**
