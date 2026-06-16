---
id: 8834c463-7aff-4d5c-9233-92b8a9f6d17d
slug: task-105
status: todo
title: 'code review: Frontmatter render uses unwrap_or_default on serde_yaml::to_string (silent corruption risk)'
severity: bug
review: "2026-06-16"
files: crates/ticketry-core/src/parser.rs, crates/ticketry-core/src/db.rs
created_at: 2026-06-16T15:59:26.134466890Z
updated_at: 2026-06-16T16:10:00Z
---

## Summary

`render_ticket`, `new_ticket_content`, `set_status_in_frontmatter` (parser.rs), and the depends-on normalizer in reindex (db.rs) all do:

```rust
let yaml = serde_yaml::to_string(&fm).unwrap_or_default();
...
format!("---\n{yaml}---\n...")
```

If serialization ever fails (problematic `extra` values, future serde_yaml changes, non-roundtrippable custom data, etc.), the ticket file is written with an empty or truncated frontmatter block. This is a silent data-corruption path for every ticket creation, status change, edit that re-renders, and some migration fixes.

## Details

- parser.rs:89 (render_ticket), :144 (new_ticket_content), :156 (set_status_in_frontmatter)
- db.rs also contains equivalent `unwrap_or_default` in normalize path (line ~950) and test helpers.
- These functions are called from `new`, `status`, `edit`, `fix`, reindex, MCP mutations, etc.
- The `Frontmatter` struct has `#[serde(flatten)] extra: HashMap<...>` which can in theory hold values that don't serialize cleanly back.

## Suggestion

- Change all three (plus the one in db) sites to propagate the error: `let yaml = serde_yaml::to_string(&fm)?;` (or map to a proper `Error::Yaml` / new variant).
- Add a unit test that injects a pathological extra value (or temporarily mocks the serializer) and asserts the write fails instead of producing garbage.
- Severity: **bug** (high-impact silent failure on a core write path).

## Acceptance criteria
- [ ] No `unwrap_or_default()` (or equivalent swallow) on frontmatter serialization in parser/db
- [ ] Errors from bad frontmatter render surface to the caller / user
- [ ] Test coverage for the failure case

---

**Identified during full codebase review (2026-06-16). Original review notes preserved in conversation history.**
