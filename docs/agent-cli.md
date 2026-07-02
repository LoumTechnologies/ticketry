# Agent-facing CLI

Ticketry's planning surface is built for agents as well as humans. These flags
collapse the create → read → edit → reindex loop into single, scriptable
commands and give every command a clean machine-readable channel.

```sh setup
DEMO=$(bash "$TESTDIR/_getting_started_setup.sh" 2>/dev/null) && cd "$DEMO"
ticketry init >/dev/null
git add -A && git commit -q --no-verify -m "chore: ticketry init"
ticketry new "Initial triage" --body "Original body." >/dev/null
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

```console
$ ticketry new "Add user authentication" --json
{"full_path":"/repo/work/task-1.task.md","id":"…","path":"work/task-1.task.md","slug":"task-1"}
```

`list --json` emits an array of full ticket records; `show --json` emits a single
record. Parse these instead of grepping prose.

Earlier, a stray `slug-or-uuid mismatch in depends_on` log line (emitted when
`--depends-on` was used) leaked the *dependency's* slug onto the output stream
and corrupted slug-scraping. Under `--json` the stdout stream is now pure JSON.

## Body at creation (`--body` / `--body-file`)

`ticketry new` accepts the ticket body inline or from a file, and writes +
indexes it in the same call — no separate `ticketry index` round-trip.

```console
$ ticketry new "Triage incoming" --body "Investigate the failing pipeline."
$ printf '## Plan\n\nShip it in two phases.\n' | ticketry new "Rollout" --body-file -
```

`--body-file -` reads the body from **stdin** — the agent-ergonomic path: emit
the whole markdown body in one shot. `--body` and `--body-file` are mutually
exclusive.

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
printf 'Reworked plan after review.\n' | ticketry edit task-1 --title "Renamed triage" --body-file -
ticketry show task-1 --plain 2>/dev/null | grep -E '^(title|description):|^  Reworked'
grep -c '^title:' work/task-1.task.md
```

```output
Updated task-1
title: Renamed triage
description:
  Reworked plan after review.
1
```

## Loud filter errors (`list -f`)

`-f key=value` filters on custom frontmatter fields. Naming a relation (which
has its own flag) or a typo used to return a silent-empty result —
indistinguishable from "no matches". It now fails loudly and points at the right
flag:

```console
$ ticketry list -f milestone=todo
Error: 'milestone' is a relation; filter with -m instead

$ ticketry list -f bogusfield=x
Error: Unknown filter field 'bogusfield'. No custom fields found on any ticket.
```

A `-f` key that is a genuine custom field (or a core column like `status`) still
filters exactly as before; only unknown keys error.

## Built-in `decision` and `doc` types

`decision` and `doc` are available as ticket types **without any
`[[ticket_types]]` config**, each with a default template. The `decision`
template is ADR-shaped (`## Context` / `## Options` / `## Decision` /
`## Consequences`); `doc` ships a simple overview template.

```console
$ ticketry new "Adopt event sourcing" --type decision
$ ticketry new "Search architecture" --type doc
```

A user-supplied `.ticketry/templates/decision.md` (or `doc.md`) overrides the
built-in template, and an explicit `--body` overrides both.

## Declarative batch planning (`plan apply`)

`ticketry plan apply <plan.yaml>` creates a milestone, all its tickets, and the
dependency edges among them in **one atomic operation**. Tickets are referenced
by a local `alias`; ticketry assigns the real slugs and wires the graph, so
`depends_on` can use **forward references** (an alias defined later in the file).

```yaml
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

```console
$ ticketry plan apply plan.yaml --json
{"api":{…,"slug":"task-3"},"ingest":{…,"slug":"task-2"},"schema":{…,"slug":"task-1"}}
```

Validation (unique aliases, known dependency aliases, an acyclic graph) runs
**before** anything is written, and any created files are rolled back on failure
— so a bad plan (duplicate alias, unknown dependency, or a cycle) leaves no
partial graph on disk:

```console
$ ticketry plan apply cyclic.yaml
Error: circular dependency detected: a → b → a
```

## See also

| Topic | Doc |
|-------|-----|
| Day-to-day workflow | [getting-started.md](getting-started.md) |
| Custom ticket types | [ticket-types.md](ticket-types.md) |
| MCP server | [mcp-setup.md](mcp-setup.md) |
