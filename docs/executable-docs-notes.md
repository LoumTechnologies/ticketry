# Executable docs: lessons learned

Notes from building the first cram + VHS + Markdown doc combo (`ticketry commits`).

## VHS

- **`Width`/`Height` are pixels**, not columns. `1200×600` is a safe default for a
  readable terminal recording.

- **`$` breaks the VHS parser** inside `Type` strings. Avoid `$()` subshell syntax.
  Instead, use a wrapper script (`_vhs_setup.sh`) that pins `DEMO` to a fixed path
  and call that from the tape.

- **`cd` in a `Hide` block doesn't survive into `Show`.** `Hide`/`Show` only control
  frame capture — they don't isolate shell state. Put any `cd` in the visible section
  so it actually runs in the recorded session.

- **Verify the final frame** with `ffmpeg -i file.gif -update 1 last.png` — the
  `Read` tool shows only the first frame of an animated GIF.

## Cram

- **Use `(re)` for variable output** — commit hashes, UUIDs, and timestamps always
  differ between runs. Regex-match those fields and assert on the stable parts
  (author names, commit messages, counts).

- **Shell state persists across `$` commands** within a `.t` file. A `cd "$DEMO"` on
  one line stays in effect for all subsequent commands in the same test.

- **The debug binary may have lints the installed binary doesn't.** When `just docs`
  uses `target/debug/ticketry`, newer warnings can bleed into expected output and
  fail the test. Fix the source (e.g. run `ticketry fix` in the setup script) rather
  than suppressing stderr in the test commands.

## Setup script

- **Time the setup** — if it takes more than 2s, VHS's `Sleep` after the hidden
  block needs headroom. Use at least 4s to be safe.

- **Run `ticketry fix` before `ticketry index`** to resolve bare slug refs (e.g. from
  `--depends-on task-1`). Otherwise the debug build's linter emits warnings that
  appear in cram's captured output.

## General

- The `.t` file is the source of truth for correctness; the `.tape` + `.gif` are for
  human-readable presentation. Keep both in sync by sharing a single `_setup.sh`.

- `cram -i docs/*.t` interactively approves output changes. `just docs` is the
  local equivalent of what the pre-commit hook runs.
