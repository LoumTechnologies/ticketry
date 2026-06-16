---
id: 7f0c75a9-9f31-4160-a6a9-daf3eb5432c8
slug: task-46
status: done
title: 'Docs: convention for @-including a ticket from CLAUDE.md or SKILL.md (zero ticketry changes required)'
relations:
  contains:
  - decc9f0e-7d03-4aba-a8b8-1bbb274e4d6b
created_at: 2026-05-21T11:16:41.851261333Z
updated_at: 2026-06-06T11:54:13.295516Z
---

Documented the `@path/to/file.md` transclusion convention in `docs/transclusion.md`:
standalone include syntax, CLAUDE.md and SKILL.md patterns for pinning active
tickets, body-only expansion for ticket files, and where includes are resolved.
Added `docs/_transclusion_setup.sh` for cram demos, `docs/transclusion.t`, and
three CLI integration tests in `transclusion_tests.rs`.
