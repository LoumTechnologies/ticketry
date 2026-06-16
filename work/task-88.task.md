---
id: 1259bd5f-4b41-4ed7-93a7-15c8bf579b06
slug: task-88
status: todo
title: 'Test suite: workflow rules and automations (unit + integration)'
assignee: Aaron Vance
relations:
  contains:
  - bfd667cd-da36-40d4-aeb8-b8565123d482
depends_on:
- 921ab59b-9dd5-4f44-bdc7-e69df076cedc
- 5029e5eb-7750-4b79-9e2c-7eb816c225f9
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: sonnet
---

Write comprehensive tests for the rules and automations subsystems. Unit tests target the pure evaluator/executor functions. Integration tests exercise the full CLI mutation paths end-to-end with a real `.ticketry.toml` and ticket files.

**Unit test targets:**
- `evaluate_rules`: all condition shapes, edge cases (missing field, null value, empty rule list)
- `fire_automations`: trigger match/miss, condition gate, chain depth, unknown `on` target

**Integration test scenarios (via CLI invocation):**
- Rule blocks `ticketry status` → non-zero exit, correct error message
- Rule warning does not block, message appears on stderr
- Automation fires on status change → effect applied, output printed
- Automation chain: task done → parent done → milestone done
- Disabled automation (`enabled = false`) does not fire
- Pre-commit hook blocks commit with staged rule violation

**Property tests (if feasible):**
- Evaluator with arbitrary field maps never panics
- Executor with depth-3 chain always terminates

## Acceptance Criteria

- [ ] Unit tests for all condition shapes in the rule evaluator
- [ ] Unit tests for all trigger/action shapes in the automation executor
- [ ] Integration tests cover: block, warn, automate, chain, disabled
- [ ] Pre-commit hook integration test (can use a temp git repo fixture)
- [ ] No test uses mocked ticket files — all use real parseable frontmatter
- [ ] All tests pass in CI without network or external dependencies
