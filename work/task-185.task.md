---
id: d68aa616-880c-4667-ae3d-84b8027ace7a
slug: task-185
status: todo
title: 'Direct .git/ path reads break in linked worktrees: current_branch unborn fallback and check_stale_fetch'
relations:
  contains:
  - 3a1d12f3-58ad-4d84-b875-9617057dde9b
created_at: 2026-07-10T01:39:17.487504Z
updated_at: 2026-07-10T03:15:46.410205Z
preferred-model: sonnet
---

**Severity: low-medium. Verdict: CONFIRMED (code path).**

Two spots assume `.git` is a directory; in a linked worktree it is a
file pointing at the real gitdir, so both silently misbehave:

1. `current_branch`'s unborn-branch fallback reads
   `repo_root/.git/HEAD` directly → falls back to "main" in a worktree.
2. `check_stale_fetch` stats `repo_root/.git/FETCH_HEAD` → the STALE_FETCH
   health warning never fires (or reads the wrong repo) in worktrees.

Use `git2::Repository::path()` (resolves the real gitdir) or
`git rev-parse --git-dir` instead.

Related: [task-157](task-157.task.md) (index.db location in worktrees) —
same family of worktree assumptions.

**Where:** `crates/ticketry-core/src/git.rs:42`,
`crates/ticketry-core/src/health/checks/fetch.rs:12`.
