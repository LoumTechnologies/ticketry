---
id: 7680b953-c8f3-441d-ad2a-32e3f257a4b0
slug: task-197
status: done
title: ticketry init offers a Claude Code SessionStart hook that installs ticketry
created_at: 2026-08-11T16:26:51.822047855Z
updated_at: 2026-08-11T16:27:20.012183377Z
---

`.instructions/ticketry.md` tells an agent how to install ticketry in a cloud
session (task-196). This removes the step: `ticketry init` now offers to write a
Claude Code `SessionStart` hook that installs it automatically.

```
ticketry init                    # prompts, interactively only
ticketry init --session-hook     # install without prompting
ticketry init --no-session-hook  # skip without prompting
```

Writes `.claude/hooks/session-start.sh` and registers it in
`.claude/settings.json` under `hooks.SessionStart`. Both must be committed to
reach anyone else's session.

## Not prompting where nobody can answer

`init` is run by scripts, CI, and agents. A blocking prompt on a non-TTY would
hang them forever — the same trap `edit` already avoids. The prompt appears only
when stdin is a terminal; otherwise `init` prints how to opt in and continues.

## The generated hook

- **Remote-only.** Guarded on `CLAUDE_CODE_REMOTE`, so it never reinstalls over
  the toolchain on a developer's own machine.
- **Cannot break session startup.** Found by running it: under
  `set -euo pipefail` an unguarded `curl | bash` propagates curl's exit code, so
  a failed download aborted the hook with exit 22 instead of degrading the
  session. The install is now `|| true`, with a capability check that warns and
  exits 0. A regression test pins this.
- **Persists PATH** via `CLAUDE_ENV_FILE`, so later tool calls in the session
  still find the binary.
- Runs `init` and `index`, because git hooks live in `.git/hooks` and the index
  is gitignored — neither survives a clone.

## Settings merge

`settings.json` is merged, not overwritten: unrelated keys, other hook events,
and pre-existing `SessionStart` entries all survive. Re-running never appends a
duplicate, and a hand-customised script is left alone. Invalid JSON is reported
without touching the file.

## Gitignore trap

If `.claude/` is gitignored the hook never reaches anyone else's session, and
git cannot re-include a file inside an ignored directory — so `init` detects it
and says to narrow the rule rather than silently doing nothing. This repo is in
exactly that state.

Also corrects a line in the product template from task-196 which told agents not
to re-run `init` in an initialized repo. `init` is idempotent and its own output
says to run it in every new clone.

14 tests: 8 unit (script content, merge semantics, idempotency, invalid JSON)
and 6 CLI-level (non-TTY does not prompt or install, both flags, flag conflict,
re-run preserves customisation, generated hook no-ops outside remote sessions).
