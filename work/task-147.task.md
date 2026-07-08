---
id: 1f4a3825-9731-4ce5-a19c-d1dc0f4667e5
slug: task-147
status: todo
title: Reference normalizer corrupts bare file-path mentions containing a slug (writes corruption to disk)
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.779222Z
updated_at: 2026-07-08T19:20:04.701811Z
preferred-model: opus
---

**Severity: high (writes corrupted content to tracked files). Verdict: CONFIRMED.**

The slug pattern `\b({})\b` treats `/` and `.` as word boundaries, and the
URL guard only protects `://` URLs, so `task-7` matches inside
`work/task-7.task.md`. The dot-exclusion in `is_slug_char` is used only by
`slug_word_match`, not the bare-ref regex.

**Failure scenario:** doc line `See work/task-7.task.md for details` →
normalize (run by health-footer refs checks and `ticketry fix`) rewrites it
to `See work/[task-7](work/task-7.task.md).task.md for details`.

**Where:** `crates/ticketry-core/src/reference/index.rs:55`, `crates/ticketry-core/src/reference/normalize.rs:311,464-466`.
