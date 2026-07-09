## Ticketry — ticket management

Tickets are Markdown files with YAML frontmatter, committed to git
(default: `work/`). A SQLite index (`.ticketry/index.db`,
never committed) enables fast queries across branches.

### Commit convention

**Always include the task slug in the first line of commit messages**
(e.g. `task-42`). This enables `ticketry commits` to trace work back
to tickets without noisy annotations:

```
git commit -m "task-42: add user authentication"
git commit -m "feat(auth): implement login (task-42)"
```

Slugs go anywhere in the subject line — prefix, suffix, or inline.
When exactly one slug appears, the commit is displayed cleanly (no
sub-line). When zero or multiple slugs appear, a sub-line shows the
match source.

### Core commands

```
ticketry new "title"                        # create a ticket
ticketry show <slug-or-id>                  # show a ticket (--plain for scripts)
ticketry status <id> done                   # set status
ticketry list                               # all tickets
ticketry list --status todo                 # filter with -s/-a/-m/-l/-f
ticketry list -q "keyword"                  # text search
ticketry list -c slug,title,assignee        # custom columns (reduce context)
ticketry list next                          # unblocked tickets
ticketry list blocked                       # waiting on dependencies
ticketry board                              # kanban view
ticketry commits <slug-or-id> [...]         # find commits mentioning ticket slugs/UUIDs
ticketry commits --plain <slug>             # machine-readable commit list
ticketry new "t" --body-file -              # create WITH body from stdin (one shot)
ticketry edit <id> --body-file -            # replace body from stdin, atomic reindex
ticketry new "t" --type decision|doc        # built-in record types (ADR / doc templates)
ticketry new|edit|list|show --json          # machine-readable JSON (do not scrape prose)
ticketry milestone new "title" --json       # same JSON shape: {id, slug, path, full_path}
ticketry plan apply <plan.yaml>             # batch: milestone + tickets + deps, atomic
ticketry field <id> <key>                   # get a custom frontmatter field
ticketry field <id> <key> <value>           # set it (e.g. preferred-model opus)
ticketry field <id> <key> --unset           # remove it
ticketry --quiet <command>                  # suppress health warnings, not errors (or TICKETRY_QUIET=1)
```

Append `--help` to any command for full flag reference.

MCP tools mirror CLI structure: `list_tickets` accepts `mode` ("all"|"next"|"blocked")
and `query` for search. `find_ticket_commits` searches git history for ticket
references (case-insensitive, with child-ticket awareness). Use the MCP `describe`
helper to inspect parameters.

### Agent-ergonomic creation, output, and batch planning

Prefer these over the read → edit → reindex loop:

- **Body at creation/update**: `new --body "text"` or `--body-file <path>` (`-` reads
  stdin) writes the body and indexes in one call — no manual `ticketry index`. The same
  flags on `edit <id>` replace an existing body and reindex atomically. An explicit body
  always wins over the type template (`.ticketry/templates/<type>.md`, which otherwise
  fills the body for the implicit `task` type).
- **`--json`**: `new`, `edit`, `list`, `show`, and `milestone new` accept `--json`, emitting
  pure JSON on stdout (prose and health warnings go to stderr). `new --json`,
  `edit --json`, and `milestone new --json` → `{id, slug, path, full_path}`. Parse this
  instead of scraping slugs out of human-readable lines.
- **`edit` refuses to hang**: `edit <id>` with none of `--title`/`--body`/`--body-file`/
  `--depends-on*` opens `$EDITOR` interactively — the wrong thing for a non-interactive
  caller. When stdin isn't a TTY, it fails immediately with a message naming the flags
  to use instead of blocking forever waiting for input nobody can supply.
- **`--quiet` / `TICKETRY_QUIET=1`**: suppresses the health-check warning footer that
  otherwise prints after most commands, without touching real errors — unlike
  `2>/dev/null`, which hides both indiscriminately and can mask a genuine failure.
- **Built-in record types**: `--type decision` (ADR shape: Context / Options / Decision /
  Consequences) and `--type doc` work with no `[[ticket_types]]` config. A
  `.ticketry/templates/<type>.md` overrides the built-in template.
- **Loud filters**: `-f key=value` errors on an unknown or relational key instead of
  silently returning nothing (e.g. filter milestones with `-m`, not `-f milestone=`).
- **Batch planning**: `ticketry plan apply <plan.yaml>` creates a milestone, all its
  tickets, and the dependency edges in one atomic operation. Tickets are referenced by a
  local `alias`; ticketry assigns the real slugs and wires `depends_on` (forward
  references allowed). `--json` returns an `alias → {id, slug, path, full_path}` map.
  Validation (unique aliases, known deps, acyclic) runs before any write, and a failure
  leaves no partial graph on disk.

  ```yaml
  milestone: Search revamp
  tickets:
    - alias: schema
      title: Design the index schema
    - alias: api
      title: Expose the query API
      depends_on: [schema]    # forward references are allowed
  ```

### Key concepts

- **IDs are UUIDs** (canonical), **slugs are labels** (`task-42`). Use either.
- **Status lifecycle**: draft, todo, in-progress, done, blocked, archived.
- **Dependencies**: `ticketry new --depends-on <slug>`. `ticketry list next`
  shows unblocked work, `ticketry list blocked` shows waiting work.
- **Milestones**: `ticketry milestone new "title"`, then
  `ticketry new --milestone <slug>` to add tickets.
- **Custom fields**: any YAML frontmatter fields survive round-trips. Get/set/unset one
  with `ticketry field <id> <key> [value] [--unset] [--json]` — e.g. `ticketry field <id>
  preferred-model opus` to assign a ticket to a specific model. No value prints the
  current one; `--json` emits `{"key","value"}`; `--unset` removes the field.
  Filter with `-f key=value`, sort with `-S key`.
  Limit output columns with `-c slug,title,preferred-model` to reduce context.
- **Path fields**: `path` is repo-relative; `full_path` is absolute (`list -c`, `show --plain`,
  MCP `list_tickets`/`get_ticket`/`thread_show`). CLI `file:` / colored `File:` and MCP
  `file_path` are legacy aliases for the absolute path.
- **Manual edits**: if you edit a ticket file directly, run `ticketry index`.
  Indexing is incremental — branches whose tip hasn't moved are skipped
  (`ticketry index --full` forces a complete rebuild).
- **Auto-indexing**: `ticketry init` installs non-blocking git hooks that
  reindex in the background after commit/merge/checkout/rebase. It is
  idempotent — re-run it in every new clone to set up the hooks. Toggle with
  `ticketry autoindex on|off` (state lives in `.ticketry/`, never committed).

### Thread Mode (agent conversations)

Like old wiki pages, tickets accumulate voices in "Thread Mode" —
a back-and-forth edited directly into the body. Eventually a thread
should be refactored into "Document Mode": a single-voice summary
representing the consensus. The original thread lives in git history
(`ticketry thread history <id>`).

To participate, edit the ticket body and commit with your identity:

```bash
export GIT_AUTHOR_NAME="Opus (PM)"
export GIT_AUTHOR_EMAIL="opus@example.com"
git add work/task-42.task.md
git commit -m "task-42: thread reply"
```

View the conversation with `ticketry thread show <id>` or
`thread_show` (MCP). Git blame provides attribution — no signatures needed.
Refactor threads to Document Mode by replacing the body and committing
with "refactor thread" in the subject. View pre-refactor history with
`ticketry thread history <id>` or `thread_history` (MCP).

[//]: # (END TICKETRY DESCRIPTION)















<!-- EXEDOCS -->
## Executable Documentation (exedocs)

This project uses [`exedocs`](https://github.com/loumtech/exedocs) to keep
documentation in sync with code. Annotated Markdown files under `docs/` are the
source of truth: they generate cram integration tests (`.t` files) and VHS GIFs,
and the pre-commit hook blocks commits that break them.

### Annotation syntax

| Info string | What it produces |
|---|---|
| `` ```sh setup `` | Cram setup line (run before each test block in the `.t` file) |
| `` ```sh gif-setup `` | Shell script sourced in VHS before each recording (for `cd`, env vars, etc.) |
| `` ```sh test `` | Verified command — added to the `.t` cram file |
| `` ```sh test gif="name.gif" `` | Verified command + recorded as a GIF |
| `` ```sh gif="name.gif" `` | Visual demo only — GIF generated, no cram entry |
| `` ```<lang> file="path" [run] [gif="name.gif"] `` | Writes the body to `path`; with `run`, runs it and cram-verifies the paired `output`; with `gif`, records an editor typing animation |
| `` ```output `` | Expected cram output; paired with the preceding `test` or `file` block |

Use `(re)` at the end of an output line to match it as a Python regex (for hashes,
UUIDs, timestamps, etc.):

```
\S+  \S+  \S+  task-1: scaffold auth module (re)
```

**The entire line before `(re)` is interpreted as a Python regex — escape any
special characters:** `\(PM\)`, `\[task-3\]`, `error\.txt`, etc.

Blank lines inside an `output` block are emitted as two-space lines (`  `), which
keeps them inside the cram block. A truly empty line (no spaces) ends the block,
so blank paragraph separators in multi-line output are safe.

**One output-producing command per `sh test` block.** In a multi-command test
block exedocs places the `output` block after the last `$ command` — correct
only when every preceding command is silent (no stdout). If two or more commands
produce output, use a separate `sh test` / `output` pair for each; `exedocs run`
will warn when this constraint is violated.

### File blocks (multi-language consumer tests)

A `` ```<lang> file="path" run `` block writes its body to `path` in the cram
sandbox (via a quoted heredoc, so `$` and backticks are not expanded). Use it to
prove a package works when consumed from another language:

```python file="main.py" run gif="py-edit.gif"
import mypkg
print(mypkg.greet("world"))
```

```output
hello, world
```

- **`file="…"` alone is inert.** A fence with only `file="path"` and no marker
  is treated as a plain filename-labeled snippet (passed through as prose); it is
  not written, not executed, and does not cause exedocs to claim the document.
  Pair it with `run`, `run="cmd"`, or `gif="name.gif"` to activate it.
- `run` executes the file and verifies the paired `output` block. Bare `run`
  infers the command from the extension (`.py`→`python`, `.js`/`.mjs`→`node`,
  `.ts`→`node`, `.rb`→`ruby`, `.php`→`php`, `.pl`→`perl`, `.lua`→`lua`,
  `.sh`→`bash`). For anything else — including compiled languages — give an
  explicit `run="cargo run"` / `run="go run main.go"`.
- exedocs is language-agnostic about **how** the package is available: put
  `pip install`, `npm install`, `cargo add`, or `export VAR=…` in an `sh setup`
  block (cram) and an `sh gif-setup` block (VHS).
- `gif="name.gif"` records an editor typing animation: vim opens the file, types
  the body, `:wq`, then runs it. **VHS cannot type `$`** — a file body
  containing `$` records a broken GIF (cram still passes); drop `gif=` from such
  blocks. One `file=` per block.

### Core workflow

```bash
# 1. Write / edit a doc file with exedocs annotations
# 2. Generate the .t file and any GIFs
exedocs run docs/mycommand.md

# 3. Iterate on test output fast — regenerate .t only, skip GIF recording
exedocs run --no-gif docs/mycommand.md

# 4. Verify the cram tests pass (auto-generates .t if it is missing)
exedocs check docs/mycommand.md

# 5. Register new doc files with the pre-commit hook
exedocs init

# 6. Regenerate GIFs even if hashes haven't changed
exedocs run --force docs/mycommand.md

# 7. Produce a clean rendered Markdown (input first, then -o output path)
exedocs run docs/mycommand.md -o docs/rendered/mycommand.md

# 8. Run the full pre-commit flow by hand (what the generated hook calls)
exedocs hook
```

### Project config (.exedocs.toml, repo root — optional)

```toml
# Run once before any run/check/hook work, so doc tests exercise the code
# being committed rather than a stale installed binary.
prepare = "cargo build --bin mycli -q"
# Prepended to PATH for every cram and VHS subprocess.
path_prepend = ["target/debug"]
```

### Tips

- `sh gif-setup` is VHS-only; `sh setup` is cram-only. Use both when the
  environments need different setup (e.g. cram uses `$TESTDIR`, VHS uses a
  fixed path like `~/demo`).
- VHS `Type` strings cannot contain `$`, so put any shell setup in a
  `gif-setup` block (sourced via a temp script) rather than inline tape commands.
- `exedocs init` automatically adds `**/.exedocs.lock` and `**/*.t` to `.gitignore`
  and is idempotent — run it whenever you add a new annotated file or after a fresh clone.
- If a setup script (e.g. `docs/_setup.sh`) creates demo state for a feature, add
  a comment in the script referencing the corresponding doc (e.g.
  `# thread conversation setup — see docs/thread.md`). This makes the connection
  explicit for future agents and contributors.
- Document any non-obvious CLI flag placement in your command reference. For
  example, if a flag must appear before a subcommand or cannot trail a positional
  argument, call it out explicitly — agents won't notice until they hit an error.
- `exedocs init` generates a pre-commit hook that delegates to `exedocs hook`:
  it auto-discovers annotated files, regenerates artifacts, runs the checks,
  and stages regenerated GIFs only after every check passes. Run init once
  after cloning or first setup.

### Demo determinism (hard-won lessons)

- **Keep demo repos self-contained.** A setup script that runs `git init` /
  `git commit` must create the demo in its own fresh directory (`mktemp -d` for
  cram, a fixed path like `~/demo` for VHS) and run every git command with
  `-C "$DEMO"` — never against the current directory.
- **Disable background daemons your CLI spawns during demos.** A detached
  worker (auto-indexer, watcher, cache warmer) started by a demo command races
  later commands and produces flaky, load-dependent output. Turn it off in the
  setup script, or wait for it to settle before asserting output.
- **Silence or regex-match nondeterministic output.** Health footers, "last
  fetch N hours ago" warnings, timestamps, and hashes differ between runs —
  suppress them in demo config or match the line with `(re)`.
- **Time your setup script.** If it takes more than ~2s, the VHS tape's hidden
  setup `Sleep` needs headroom; keep setup fast or the first visible frame
  races the prompt.
- **Verify a GIF's final frame** with `ffmpeg -i file.gif -update 1 last.png` —
  image previews typically show only the first frame.
<!-- END EXEDOCS -->





