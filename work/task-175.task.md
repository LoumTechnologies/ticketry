---
id: e5f6c814-02b2-41db-abe9-389024b7c144
slug: task-175
status: done
title: 'docs/commits.md cram test is flaky: BARE_TICKET_REFS health warning races with demo background autoindex'
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T13:17:46.730235Z
updated_at: 2026-07-08T13:17:46.730235Z
---

**Severity: high (intermittently blocks every commit via the pre-commit hook). Verified flaky 2026-07-08.**

`exedocs check docs/commits.md` intermittently fails with a spurious health
warning injected into every command's output in the cram demo:

    ticketry: 1 warning(s)
      [BARE_TICKET_REFS] 1 bare ticket reference(s) in 1 file(s)

**Evidence of flakiness:** the identical command under an identical captured
environment (env -i replay of the hook env) both passed 3/3 and failed 2/3 in
back-to-back batches; plain runs usually pass. Failures are far more likely
inside the real pre-commit hook (system under load during commit). Inspecting a
failing run's persisted demo dir minutes later shows NO warning — the state is
transient.

**Likely mechanism:** docs/_setup.sh's demo runs `ticketry init`, installing
background git hooks that reindex after every demo commit. The health footer
(BARE_TICKET_REFS in health/checks/refs.rs) compares markdown files against the
TicketIndex from .ticketry/index.db; when it runs while a background reindex is
mid-write, the slug set is transiently wrong and a normal mention counts as a
bare ref. Related: [task-161](../work/task-161.task.md) (health footer cost/architecture), [task-143](../work/task-143.task.md)
(background reindexer lock contention).

**Fix directions:** make the health check read a consistent snapshot (single
transaction), have the demo setup disable autoindex (`ticketry autoindex off`)
or wait for background reindex completion, or suppress the health footer in
cram demos via TICKETRY_QUIET=1 in the exedocs setup block.

**Where:** docs/_setup.sh, crates/ticketry-core/src/health/checks/refs.rs, docs/commits.md setup block.