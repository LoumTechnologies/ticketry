# Agent-facing CLI

Ticketry's planning surface is built for agents as well as humans. These flags
collapse the create → read → edit → reindex loop into single, scriptable
commands and give every command a clean machine-readable channel.

```sh setup
DEMO=$(bash "$TESTDIR/_agent_cli_setup.sh" 2>/dev/null) && cd "$DEMO"
```

| Feature | Flag / command |
|---------|----------------|
| Machine-readable output | `new`/`edit`/`list`/`show --json` |
| Body at creation | `new --body` / `new --body-file -` |
| Title/body update | `edit --title` / `edit --body-file -` |
| Loud filter errors | `list -f` validates the key |
| Built-in record types | `new --type decision` / `new --type doc` |
| Declarative batch | `plan apply <plan.yaml>` |

## Machine-readable output (`--json`)

`new`, `edit`, `list`, and `show` all accept `--json`, which writes **only** JSON
to stdout (prose and health warnings stay on stderr). No more scraping slugs out
of human-readable lines.

`new --json` and `edit --json` emit a compact object with exactly `id`, `slug`,
`path`, and `full_path` (`path` is repo-relative, `full_path` absolute):

```sh test
ticketry new "Add user authentication" --json 2>/dev/null | grep -o '"slug":"task-1"'
```

```output
"slug":"task-1"
```

```sh test
ticketry new "User profile page" -d task-1 --json 2>/dev/null | grep -oE '"(id|slug|path|full_path)":' | sort -u
```

```output
"full_path":
"id":
"path":
"slug":
```

The second example passes `-d task-1` (a dependency). Earlier, a stray
`slug-or-uuid mismatch in depends_on` log line leaked the *dependency's* slug
onto the output stream and corrupted slug-scraping; under `--json` the stream is
now pure JSON.

`list --json` emits an array of full ticket records; `show --json` emits a single
record:

```sh test
ticketry list --json 2>/dev/null | grep -c '"slug":'
```

```output
2
```

```sh test
ticketry show task-1 --json 2>/dev/null | grep -o '"slug": "task-1"'
```

```output
"slug": "task-1"
```

## Body at creation (`--body` / `--body-file`)

`ticketry new` accepts the ticket body inline or from a file, and writes +
indexes it in the same call — no separate `ticketry index` round-trip.

```sh test
ticketry new "Triage incoming" --body "Investigate the failing pipeline." --json 2>/dev/null | grep -o '"slug":"task-3"'
```

```output
"slug":"task-3"
```

```sh test
ticketry show task-3 --json 2>/dev/null | grep -o 'Investigate the failing pipeline.'
```

```output
Investigate the failing pipeline.
```

`--body-file -` reads the body from **stdin** — the agent-ergonomic path: emit
the whole markdown body in one shot.

```sh test
printf '## Plan\n\nShip it in two phases.\n' | ticketry new "Rollout" --body-file - 2>/dev/null | grep -o 'Created task-4'
```

```output
Created task-4
```

```sh test
ticketry show task-4 --json 2>/dev/null | grep -o 'Ship it in two phases.'
```

```output
Ship it in two phases.
```

`--body` and `--body-file` are mutually exclusive:

```sh test
ticketry new "Bad" --body x --body-file - 2>&1 | grep -o 'cannot be used with'
```

```output
cannot be used with
```

When no explicit body is given, `new` falls back to the type's template at
`.ticketry/templates/<type>.md` (the implicit `task` type uses `task.md`), so a
shipped template is actually applied instead of producing an empty body.

## Updating title and body (`edit --title` / `--body-file`)

`ticketry edit` mirrors `new` on the write side: `--title` updates the canonical
title field, while `--body` / `--body-file` / `--body-file -` replace the body.
These flags bump `updated_at` and reindex atomically with no `$EDITOR` and no
manual `ticketry index`. With no non-interactive flag, `edit` opens `$EDITOR` as
before.

```sh test
printf 'Reworked plan after review.\n' | ticketry edit task-1 --title "Renamed triage" --body-file - 2>/dev/null
```

```output
Updated task-1
```

```sh test
ticketry show task-1 --plain 2>/dev/null | grep -E '^(title|description):|^  Reworked'
```

```output
title: Renamed triage
description:
  Reworked plan after review.
```

`edit --title` updates the title in place — it does not leave a stray duplicate
`title:` key in the frontmatter:

```sh test
grep -c '^title:' work/task-1.task.md
```

```output
1
```

```sh test
ticketry show task-1 --json 2>/dev/null | grep -o 'Reworked plan after review.'
```

```output
Reworked plan after review.
```

## Loud filter errors (`list -f`)

`-f key=value` filters on custom frontmatter fields. Naming a relation (which
has its own flag) or a typo used to return a silent-empty result —
indistinguishable from "no matches". It now fails loudly and points at the right
flag:

```sh test
ticketry list -f milestone=todo 2>&1 | grep -o 'is a relation; filter with -m instead'
```

```output
is a relation; filter with -m instead
```

```sh test
ticketry list -f bogusfield=x 2>&1 | grep -o "Unknown filter field 'bogusfield'"
```

```output
Unknown filter field 'bogusfield'
```

A `-f` key that is a genuine custom field (or a core column like `status`) still
filters exactly as before; only unknown keys error.

## Built-in `decision` and `doc` types

`decision` and `doc` are available as ticket types **without any
`[[ticket_types]]` config**, each with a default template. The `decision`
template is ADR-shaped:

```sh test
ticketry new "Adopt event sourcing" --type decision --json 2>/dev/null | grep -o '"slug":"decision-1"'
```

```output
"slug":"decision-1"
```

```sh test
ticketry show decision-1 --json 2>/dev/null | grep -oE '## (Context|Options|Decision|Consequences)' | sort -u
```

```output
## Consequences
## Context
## Decision
## Options
```

```sh test
ticketry new "Search architecture" --type doc --json 2>/dev/null | grep -o '"slug":"doc-1"'
```

```output
"slug":"doc-1"
```

A user-supplied `.ticketry/templates/decision.md` (or `doc.md`) overrides the
built-in template, and an explicit `--body` overrides both.

## Declarative batch planning (`plan apply`)

`ticketry plan apply <plan.yaml>` creates a milestone, all its tickets, and the
dependency edges among them in **one atomic operation**. Tickets are referenced
by a local `alias`; ticketry assigns the real slugs and wires the graph, so
`depends_on` can use **forward references** (an alias defined later in the file).
Write the plan:

```sh test
printf 'milestone: Search revamp\ntickets:\n  - alias: schema\n    title: Design the index schema\n  - alias: ingest\n    title: Build the ingest pipeline\n    depends_on: [schema]\n  - alias: api\n    title: Expose the query API\n    depends_on: [schema, ingest]\n' > plan.yaml
```

```sh test
cat plan.yaml
```

```output
milestone: Search revamp
tickets:
  - alias: schema
    title: Design the index schema
  - alias: ingest
    title: Build the ingest pipeline
    depends_on: [schema]
  - alias: api
    title: Expose the query API
    depends_on: [schema, ingest]
```

Each ticket may carry an optional `body:` (same semantics as `new --body`).
`apply --json` reports a map of `alias → {id, slug, path, full_path}`:

```sh test
ticketry plan apply plan.yaml --json 2>/dev/null | grep -oE '"(api|ingest|schema)":' | sort -u
```

```output
"api":
"ingest":
"schema":
```

The milestone now contains all three tickets:

```sh test
ticketry milestone show milestone-1 2>/dev/null | grep -cE 'Design the index schema|Build the ingest pipeline|Expose the query API'
```

```output
3
```

Validation (unique aliases, known dependency aliases, an acyclic graph) runs
**before** anything is written, and any created files are rolled back on failure
— so a bad plan leaves no partial graph on disk:

```sh test
printf 'milestone: Broken\ntickets:\n  - {alias: a, title: First, depends_on: [b]}\n  - {alias: b, title: Second, depends_on: [a]}\n' > cyclic.yaml
```

```sh test
ticketry plan apply cyclic.yaml 2>&1 | grep -o 'circular dependency detected'
```

```output
circular dependency detected
```

## See also

| Topic | Doc |
|-------|-----|
| Day-to-day workflow | [getting-started.md](getting-started.md) |
| Custom ticket types | [ticket-types.md](ticket-types.md) |
| MCP server (mirrors these commands) | [mcp-setup.md](mcp-setup.md) |
