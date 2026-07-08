---
id: 4548da11-9b33-4766-9966-fc790bd8bea7
slug: task-137
status: done
title: 'Fix agent-session papercuts: edit TTY hang, --quiet, milestone --json'
created_at: 2026-07-08T00:24:20.329137Z
updated_at: 2026-07-08T00:24:20.329137Z
---

Feedback from an AI coding session using ticketry surfaced three issues, addressed here:

1. `ticketry edit <id>` with no mutation flags and no TTY attached used to try
   to open $EDITOR and hang forever. It now detects a non-terminal stdin and
   fails immediately, naming the non-interactive flags to use instead.
2. Health warnings and real errors both went to stderr, so `2>/dev/null` to
   silence repeated warnings also silenced genuine failures. Added a global
   `--quiet` flag / `TICKETRY_QUIET` env var that suppresses only the
   health-check warning footer, never command errors.
3. `milestone new` rejected `--json` while `new`/`edit`/`list`/`show` all
   accept it. It now emits the same `{id, slug, path, full_path}` shape.

Also noted as working well (no change needed): `--body-file -` + `--json` on
`new`, repeated `--depends-on`, `--type doc` auto-slugging, and the
`field`-on-title error message pointing at the fix.