---
id: 03694b15-78e7-4aaa-96fb-e5c2fe642526
slug: task-151
status: todo
title: Normalizer treats the first '---' anywhere in a file as a frontmatter opener, disabling normalization mid-document
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.799866Z
updated_at: 2026-07-08T19:22:17.192989Z
preferred-model: sonnet
---

**Severity: medium. Verdict: CONFIRMED.**

The opener check (`line.trim() == "---"` with no line-index/position guard)
fires on a thematic-break `---` in a frontmatter-less markdown file, setting
`in_frontmatter = true`; every line until the next `---` or EOF is copied
through unnormalized — bare refs and stale links in that region are silently
never fixed.

**Where:** `crates/ticketry-core/src/reference/normalize.rs:94-129`.
