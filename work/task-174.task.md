---
id: 26fa0527-1b74-491c-bf7e-6ad1a20ea5ae
slug: task-174
status: done
title: Pre-commit exedocs cram run inherits git hook env — demo git commits leak into the main repo
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:39:36.046443Z
updated_at: 2026-07-09T19:38:47.285393Z
preferred-model: sonnet
upstream: exedocs/task-11
---

**Severity: high (wrote stray commits to the user's repo). Discovered live 2026-07-08. Fixed upstream; verified closed 2026-07-09.**

During a real `git commit`, a stray empty commit with message "init" appeared on
the MAIN repository's master — the demo `git commit --allow-empty -m "init"`
from docs/_setup.sh executing against the main repo. git exports
`GIT_INDEX_FILE` (relative), `GIT_PREFIX`, `GIT_AUTHOR_*` etc. to pre-commit
hooks, and those leaked through `exedocs run/check` into the cram/VHS demo
subprocesses, letting a nested demo commit resolve the outer repo.

**Fix (upstream, exedocs/[task-11](../work/done/task-11.task.md), commit 99dda22):** exedocs scrubs
GIT_INDEX_FILE / GIT_DIR / GIT_WORK_TREE / GIT_PREFIX / GIT_AUTHOR_* /
GIT_EDITOR / GIT_EXEC_PATH from every cram and VHS subprocess it spawns, so
demo git operations can only ever act on the demo repo. The scrub lives at the
spawn sites (not the generated hook), which is why a regenerated hook looked
unchanged when this was first verified.

**Verified 2026-07-09:** installed exedocs includes the scrub; a real commit
through the full hook (ticketry checks + `exedocs hook` running all 5 doc
suites) produced exactly one commit — no stray "init", clean status after.
This repo's usage was also streamlined at the same time: the hook now delegates
to `exedocs hook` (stages regenerated GIFs only after all checks pass —
exedocs/[task-12](../work/done/task-12.task.md)), and `.exedocs.toml` builds and PATH-prepends target/debug so
doc tests exercise the code being committed (exedocs/[task-13](../work/todo/task-13.task.md)).
