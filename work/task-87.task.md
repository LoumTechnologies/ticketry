---
id: 5029e5eb-7750-4b79-9e2c-7eb816c225f9
slug: task-87
status: todo
title: Execute automations post-write in mutation commands; print applied actions
assignee: Silas Brooks
relations:
  contains:
  - bfd667cd-da36-40d4-aeb8-b8565123d482
depends_on:
- 32bed85c-6cc0-4eed-bebf-355de3b76bbe
- db863349-0782-459f-b968-9d2b57c0fe46
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: sonnet
---

Wire `fire_automations` into mutation commands (`status`, `set`, `edit`) immediately after the file write succeeds. Collect effects, apply each to the relevant ticket file, print a summary line per effect, then re-stage if called from a pre-commit context.

Print format (consistent with existing auto-derive output style):
```
task-42: in-progress → done
  ↳ task-5: done (auto: AUTO_CLOSE_PARENT)
  ↳ milestone-3: done (auto: AUTO_CLOSE_MILESTONE)
```

If an automation effect itself triggers further automations (chain), apply and print those too, indented one additional level.

The MCP paths (`set_status`, etc.) must also fire automations and include effects in the response JSON under an `automations_applied` key.

## Acceptance Criteria

- [ ] Automations fire after every successful mutation in CLI and MCP paths
- [ ] Each applied effect prints on its own indented line
- [ ] Chained effects print at increased indent level
- [ ] MCP response includes `automations_applied: [{ target, action, code }]`
- [ ] If no automations are configured, no overhead and no output change
- [ ] Effect application is atomic per target: if writing an effect fails, remaining effects still attempt
