---
id: b57a1f67-7661-4dd1-abcb-003a9422a11c
slug: task-42
status: done
title: 'Markdown transclusion parser: resolve @path/to/file.md includes in ticket bodies for CLI show command'
relations:
  contains:
  - decc9f0e-7d03-4aba-a8b8-1bbb274e4d6b
created_at: 2026-05-21T11:16:31.853438538Z
updated_at: 2026-06-06T11:54:13.367913Z
---

Implemented `resolve_transclusions` in `ticketry-core` and wired it into `ticketry show`.
Standalone `@path/to/file.md` lines (repo-root-relative) are expanded inline; ticket
files contribute body only; circular and missing includes get bracketed markers.