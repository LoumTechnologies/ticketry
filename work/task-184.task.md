---
id: 1fb65c34-5110-4636-85f7-1de017f12f6e
slug: task-184
status: todo
title: Frontmatter.extra is a flattened HashMap — custom-field order is nondeterministic on every rewrite (noisy git diffs)
relations:
  contains:
  - 3a1d12f3-58ad-4d84-b875-9617057dde9b
created_at: 2026-07-10T01:39:17.484534Z
updated_at: 2026-07-10T03:15:45.557330Z
preferred-model: sonnet
---

**Severity: low-medium (git-native papercut). Verdict: CONFIRMED.**

`extra: HashMap<String, serde_yaml::Value>` with `#[serde(flatten)]`
serializes in hash-iteration order, which varies per process. Any
rewrite (a status change rewrites the whole frontmatter) can reshuffle
custom fields, producing spurious diffs in a tool whose core pitch is
clean git history for tickets. `relations` already uses `BTreeMap` for
exactly this reason.

**Fix:** switch `extra` to `BTreeMap` (or `IndexMap` if insertion order
should be preserved) in both `Frontmatter` and `Ticket`.

**Where:** `crates/ticketry-core/src/ticket.rs:99,131`.
