---
id: a8060dd7-525a-4e7a-92bc-2c1fb30fa2da
slug: task-163
status: todo
title: word_level_blame spawns 2x the needed git show subprocesses (prev_content refetched each iteration)
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.874329Z
updated_at: 2026-07-08T19:24:09.693686Z
preferred-model: haiku
---

**Severity: perf, minor. Verdict: high-confidence (finder-verified).**

The history loop re-fetches `prev_content` via a fresh `git show` even
though the same content was fetched as `curr_content` in the previous
iteration. A 50-commit thread spawns ~99 subprocesses where 50 suffice —
carry `curr_content` forward across iterations.

**Where:** `crates/ticketry-core/src/thread.rs:199`.
