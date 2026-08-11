# Getting started

This guide walks through the day-to-day ticketry workflow: initialize a repo,
create tickets, query them, and update status. For commit tracing, thread
conversations, and agent integration, see the other docs listed in
[README.md](README.md).

```sh setup
DEMO=$(bash "$TESTDIR/_getting_started_setup.sh" 2>/dev/null) && cd "$DEMO"
```

## Install

**macOS / Linux:**

```sh
curl -fsSL https://raw.githubusercontent.com/LoumTechnologies/ticketry/master/install.sh | bash
```

**Windows (PowerShell):**

```powershell
irm https://raw.githubusercontent.com/LoumTechnologies/ticketry/master/install.ps1 | iex
```

Both binaries install to `~/.local/bin` by default
(`%LOCALAPPDATA%\Programs\ticketry` on Windows), and each download is verified
against the release's `SHA256SUMS`. See the
[README](../README.md#install) for `INSTALL_DIR`, `VERSION`, and other options.

**From source** (needs a [Rust toolchain](https://rustup.rs)):

```sh
cargo install --git https://github.com/LoumTechnologies/ticketry ticketry-cli ticketry-mcp
```

From a clone of this repository:

```sh
cargo install --path crates/ticketry-cli
cargo install --path crates/ticketry-mcp   # optional MCP server
```

Either `cargo install` route puts the binaries in `~/.cargo/bin`.

### Staying up to date

```sh
ticketry update           # install the latest release
ticketry update --check   # report whether one is available, install nothing
```

This replaces both binaries in place after verifying the release checksums. It
is the only ticketry command that uses the network, and it never runs on its own
— there is no background version check. If you installed via `cargo install`,
re-run that instead.

## Initialize a repository

Ticketry requires a git repository. Run `git init` first if needed, then:

```sh test
ticketry init 2>&1 | grep -E 'Created \.ticketry|initialized'
```

```output
Created .ticketry.toml and work/ directory.
ticketry initialized. Run `ticketry index` to build the database.
```

```sh test
git add -A && git commit -q --no-verify -m "chore: ticketry init"
```

`ticketry init` is **idempotent** — safe to re-run in every clone. It scaffolds:

- `.ticketry.toml` — project configuration (committed)
- `work/` — default ticket directory (committed)
- `.ticketry/` — local SQLite index and state (gitignored)
- `.instructions/ticketry.md` and `.instructions/ticketry-config.md` — agent instruction modules
- `AGENTS.md` with `@.instructions/…` include lines, and `CLAUDE.md` pointing at `@AGENTS.md`
- Git hooks that keep the index fresh after commit, merge, checkout, and rebase

Toggle background indexing with `ticketry autoindex on|off`. Re-run `ticketry init`
in each new clone to install hooks; hook state lives in `.git/hooks`, not in git.

## Create tickets

```sh test
ticketry new "Add user authentication" 2>&1 | grep -q 'Created task-1' && echo created
```

```output
created
```

```sh test
ticketry new "Email notification service" >/dev/null
ticketry new "User profile page" --depends-on task-1 >/dev/null
git add work/ && git commit -q --no-verify -m "chore: scaffold tickets"
ticketry index >/dev/null 2>&1
```

Each ticket is a Markdown file with YAML frontmatter. The `new` command assigns
the next slug (`task-1`, `task-2`, …) and writes the file under `work/` by
default.

Common flags:

```
ticketry new "title" --status draft
ticketry new "child task" --parent task-1
ticketry new "blocked work" --depends-on task-1,task-2
ticketry new "sprint item" --milestone milestone-1
ticketry new "title" --edit          # open in $EDITOR immediately
```

Commit new ticket files to git like any other source file:

```sh
git add work/ && git commit -m "chore: add tickets"
```

Include the task slug in commit messages so `ticketry commits` can trace work
back to tickets — see [commits.md](commits.md).

## List tickets

```sh test
ticketry list -c slug,status,title 2>/dev/null | grep -c 'task-'
```

```output
3
```

```sh test
ticketry list -c slug,status,title 2>/dev/null | grep 'tickets on'
```

```output
  3 tickets on master
```

**Filter by status** — use `--status` or a shortcut subcommand:

```
ticketry list --status todo
ticketry list done
ticketry list in-progress
```

Place flags before the status name when combining: `ticketry list -c slug,title done`.

**Search** by title or description:

```
ticketry list -q "authentication"
```

**Custom fields** — any YAML frontmatter key is queryable:

```
ticketry list -f "priority=high"
ticketry list -f "effort<=3" -f "assignee=nate"
ticketry list -S -priority              # sort descending
ticketry list -c full_path,path,slug,title,effort  # full_path is absolute; path is repo-relative
```

**Path fields** — ticket file locations use consistent names across CLI and MCP:

| Field | Meaning | Example |
|-------|---------|---------|
| `path` | Repo-relative file location | `work/task-49.task.md` |
| `full_path` | Absolute filesystem path | `/home/user/src/ticketry/work/task-49.task.md` |
| `file` | Legacy alias for absolute (`show --plain`, colored `File:`) | same as `full_path` |

`ticketry list -c path,full_path` and `ticketry show <id> --plain` expose both standard
fields. MCP `list_tickets`, `get_ticket`, `board`, and `thread_show` return `path` and
`full_path`; `thread_show` also includes `file_path` (legacy alias for `full_path`).

**Dependencies:**

```sh test
ticketry list next -c slug,title,blocked-by 2>/dev/null | grep -c 'task-'
```

```output
2
```

```sh test
ticketry list next -c slug,title,blocked-by 2>/dev/null | grep 'unblocked'
```

```output
  2 unblocked tickets on master
```

```sh test
ticketry list blocked -c slug,title,waiting-on 2>/dev/null | grep task-3
```

```output
.*task-3.*User profile page.*task-1.* (re)
```

```sh test
ticketry list blocked -c slug,title,waiting-on 2>/dev/null | grep 'blocked ticket'
```

```output
  1 blocked ticket on master
```

- `ticketry list next` — tickets with no unfinished dependencies (ready to work)
- `ticketry list blocked` — tickets waiting on other tickets

## Show a ticket

```sh test
ticketry show task-1 --plain 2>/dev/null | grep -E '^(slug|status|title):'
```

```output
slug: task-1
title: Add user authentication
status: todo
```

Use a slug (`task-1`), bare numeric alias (`1` when unambiguous), or UUID.
`--plain` emits a stable, script-friendly format; omit it for the default
human-readable view. When a numeric alias matches more than one ticket, the
CLI prints a short candidate list and asks for the full slug or UUID.

`ticketry show` expands `@path/to/file.md` transclusion lines in the ticket body.
See [transclusion.md](transclusion.md).

## Update status

Read the current status:

```sh test
ticketry status task-1 --plain 2>/dev/null
```

```output
todo
```

Set a new status:

```sh test
ticketry status task-1 in-progress 2>&1 | grep "in-progress"
```

```output
task-1: 'todo' → 'in-progress'
```

Valid statuses come from `.ticketry.toml` (default: `draft`, `todo`, `in-progress`,
`done`, `blocked`, `archived`). Workflow rules in the config can block transitions —
see [workflow-rules.md](workflow-rules.md).

## Index and autoindex

The SQLite index powers fast queries. It rebuilds automatically on every command
for the current branch, and background hooks reindex after git events when
autoindex is enabled.

```sh
ticketry index          # reindex all branches and worktrees
ticketry index --full   # force a complete rebuild
ticketry autoindex status
```

If you edit ticket files directly (outside `ticketry` commands), run
`ticketry index` to refresh the index. Incremental indexing skips branches whose
tip hasn't moved; `--full` forces everything. See [specs/indexing.md](specs/indexing.md)
for the full indexing model.

## Kanban board and TUI

```sh
ticketry board          # terminal kanban view
ticketry ui             # full TUI + web UI at http://127.0.0.1:7890
```

`ticketry ui` starts a terminal UI and automatically serves a browser kanban
board at **http://127.0.0.1:7890**. The web UI shows one column per configured
status, with ticket cards you can:

- **Drag and drop** between columns to change status (calls the same API as the detail-panel arrows)
- **Click** a card to open its detail panel (description, acceptance criteria, dependencies, and more)
- **Filter** by id, title, status, assignee, or labels
- **Create** new tickets or **Sync** to reindex from disk

## Milestones

```sh
ticketry milestone new "Sprint 4"
ticketry new "Implement login" --milestone milestone-1
ticketry milestone show milestone-1
ticketry milestone add task-2 milestone-1
```

## Next steps

| Topic | Doc |
|-------|-----|
| Commit tracing | [commits.md](commits.md) |
| Agent conversations | [thread.md](thread.md) |
| MCP server setup | [mcp-setup.md](mcp-setup.md) |
| Configuration reference | [configuration.md](configuration.md) |
| Custom ticket types | [ticket-types.md](ticket-types.md) |
