---
id: beb24929-881f-4e6f-b23c-56ec24dcbabb
slug: task-181
status: todo
title: highlight_slugs applies byte offsets from to_lowercase() to the original subject — non-ASCII subjects can panic
relations:
  contains:
  - 3a1d12f3-58ad-4d84-b875-9617057dde9b
created_at: 2026-07-10T01:39:17.476095Z
updated_at: 2026-07-10T03:15:44.131525Z
preferred-model: opus
---

**Severity: low-medium (panic on exotic input). Verdict: CONFIRMED (code path).**

Match positions are found in `subject.to_lowercase()` but sliced out of
the original `subject`. `to_lowercase()` changes byte length for some
characters (e.g. `İ` U+0130 → 2 code points), shifting every subsequent
offset — mis-highlighting at best, `&subject[start..end]` char-boundary
panic at worst. Any commit subject containing such a character before a
slug triggers it in `ticketry commits`.

**Fix sketch:** search case-insensitively without re-lowercasing the
whole string (per-candidate `eq_ignore_ascii_case` windows — slugs are
ASCII), so offsets always index the original string.

**Where:** `crates/ticketry-cli/src/commands/commits.rs:450-499`.
