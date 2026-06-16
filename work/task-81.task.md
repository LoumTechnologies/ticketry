---
id: 921ab59b-9dd5-4f44-bdc7-e69df076cedc
slug: task-81
status: done
title: Hard-fail rule violations in mutation commands (status, set, edit)
assignee: Silas Brooks
relations:
  contains:
  - bbdd2573-5a4b-430e-bc39-1d84b95be2af
depends_on:
- 2a48a800-5082-4381-9984-ed73985b74de
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: sonnet
---

Wire `evaluate_rules` into the three mutation commands that write ticket frontmatter: `status`, `set`, and `edit`. Rules are evaluated **before** the file is written. On any `Error`-severity violation, the command exits non-zero with a clear message naming the violated rule code and what is needed to satisfy it.

For `edit`, evaluation happens after the editor closes and the new frontmatter is parsed, before the file is saved. If violations are found, the user is prompted: abort or re-open the editor.

Message format:
```
error[RULE_CODE]: <rule message>
  → to satisfy: ticketry set task-42 reviewed_by=alice
```

`Warning`-severity violations do not block the command — they print to stderr and the command proceeds.

## Acceptance Criteria

- [ ] `ticketry status <id> <new>` fails with non-zero exit on Error-severity violation
- [ ] `ticketry set` fails on Error-severity violation when the change triggers a rule
- [ ] `ticketry edit` prompts abort-or-reopen when violations detected after editor closes
- [ ] Warning-severity violations print to stderr but do not block
- [ ] Error message includes rule code, human message, and suggested fix command
- [ ] No file is written if any Error violation fires
- [ ] Passing all rules: command succeeds and file is written exactly as before
