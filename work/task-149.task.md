---
id: 4567d568-bace-4c35-be47-6a50733565e4
slug: task-149
status: todo
title: apply_word_diff over-extends spans straddling an Equal chunk — overlapping spans, duplicated attributed text
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.789560Z
updated_at: 2026-07-08T19:20:20.320739Z
preferred-model: opus
---

**Severity: medium. Verdict: CONFIRMED (arithmetic traced).**

The span start is clipped to the Equal chunk (`saturating_sub`) but the full
unclipped `span_len` is still added, shifting the end right by the clipped
amount. With X owning old 0..10, Y owning 10..20 and an Equal chunk over
5..15: X maps to `new_pos..new_pos+10` (should be `..+5`), overlapping Y;
the merge pass only coalesces adjacent same-author spans, so
`build_thread_view` emits the overlap twice, attributed to both authors.
No test covers a span straddling an Equal-chunk boundary.

**Where:** `crates/ticketry-core/src/thread.rs:243-246,270-280`.
