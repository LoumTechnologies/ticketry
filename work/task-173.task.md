---
id: 8c11d262-9592-44a2-83bd-4798c57aecd3
slug: task-173
status: todo
title: 'Docs housekeeping: untrack docs/agent-cli.t + docs/.exedocs.lock; add required cross-ref comments to docs/_setup.sh'
relations:
  contains:
  - e3abdba0-2cd4-4c3e-a15d-1b745fdc3365
created_at: 2026-07-08T11:23:22.939278Z
updated_at: 2026-07-08T11:23:22.939278Z
---

**Severity: conventions (AGENTS.md). Finder: conventions (quote-verified).**

(1) docs/agent-cli.t and docs/.exedocs.lock are still git-tracked despite
`.gitignore` containing `**/.exedocs.lock` and `**/*.t` — tracked files
ignore gitignore, so every `exedocs run/check` produces dirty-worktree noise
(visible in current git status). Commit 95ba6d0 ("drop tracked .t files")
missed these two. Fix: `git rm --cached docs/agent-cli.t docs/.exedocs.lock`.
(2) docs/_setup.sh builds the thread/commits demo state with no comment
referencing docs/thread.md / docs/commits.md, violating the AGENTS.md tip
that names this very file as its example; every other setup script carries
the comment.

**Where:** `docs/agent-cli.t:1`, `docs/_setup.sh:114`.
