---
id: 5a98b33f-eeac-482c-9fa5-da133e5ec4e7
slug: task-103
status: done
title: Verify ticketry agents output matches committed section in pre-commit hook
assignee: Devon Vance
relations:
  contains:
  - 8c7cda35-7952-4921-9763-7f5590b7ae02
depends_on:
- bff4c0b9-9384-4a49-9717-4eae54908c3a
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: haiku
---

Add a pre-commit check that verifies the committed AGENTS.md (or a dedicated `WORKFLOW.md`) contains an up-to-date `ticketry agents` section. If the config has changed but the committed section has not been regenerated, the hook warns (not errors, since AGENTS.md may be separately maintained).

Implementation: the section is delimited with stable markers:
```
<!-- ticketry agents: begin -->
...generated content...
<!-- ticketry agents: end -->
```

The hook runs `ticketry agents`, extracts the current committed section between the markers, diffs them. If they differ, print a warning and suggest: `ticketry agents --output AGENTS.md`.

Warn only (not error) — the config change may be intentional mid-PR and the agent doc can be updated in a follow-up commit.

## Acceptance Criteria

- [x] Pre-commit hook detects a stale `ticketry agents` section and warns
- [x] Warning message includes the suggested fix command
- [x] No markers in committed file → check skipped silently
- [x] Identical output → no warning, no overhead
- [x] Check does not block the commit (warning only)
- [x] Markers survive normal editing of the surrounding AGENTS.md content
