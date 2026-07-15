# Configuration

Ticketry reads project settings from `.ticketry.toml` at the repository root.
The file is committed to git alongside your tickets. Local state (the SQLite
index, autoindex toggle) lives in `.ticketry/`, which is gitignored.

Run `ticketry init` to scaffold a default config. Edit `.ticketry.toml` and
commit changes like any other project file.

## Default scaffold

`ticketry init` creates:

```toml
[statuses]
list = ["draft", "todo", "in-progress", "done", "blocked", "archived"]
default = "todo"
terminal = ["done", "archived"]

[ticket]
id_prefix = "task"
milestone_prefix = "milestone"
doc_prefix = "doc"
decision_prefix = "decision"
default_location = "work"
```

The scaffold also includes default workflow automations (auto-close parent when
all children finish). See [workflow-automations.md](workflow-automations.md).

## `[statuses]`

| Key | Type | Meaning |
|-----|------|---------|
| `list` | array of strings | All valid status values |
| `default` | string | Status assigned to new tickets |
| `terminal` | array of strings | Completion statuses — excluded from `list next` / `list blocked`; dependencies in terminal status are considered satisfied |

Any string in `list` works as a `ticketry list <status>` shortcut. Customize
the list to match your team's workflow.

## `[ticket]`

| Key | Type | Default | Meaning |
|-----|------|---------|---------|
| `id_prefix` | string | `"task"` | Slug prefix for tickets (`task-1`, `task-2`, …) |
| `milestone_prefix` | string | `"milestone"` | Slug prefix for milestones |
| `doc_prefix` | string | `"doc"` | Slug prefix for documentation entities |
| `decision_prefix` | string | `"decision"` | Slug prefix for architectural decision records |
| `default_location` | string | `"work"` | Directory where `ticketry new` writes files |
| `definition_of_done` | array of strings | `[]` | Default acceptance-criteria items on new tickets |
| `min_body` | integer | none | Warn when a new ticket body is shorter than this many characters |
| `default_type` | string | none | Default `[[ticket_types]]` name when `--type` is omitted |

## `[[ticket_types]]`

Optional custom ticket types with per-type slug prefixes, parent/child hierarchy,
named relations, and validated field schemas. When the array is empty, ticketry
uses a single implicit `task` type with the global `id_prefix`.

Full schema and examples: [ticket-types.md](ticket-types.md).

Regenerate the agent-facing summary after editing types:

```sh
ticketry agents --output   # rewrite .instructions/ticketry-config.md + ensure @ include
ticketry agents --check    # warn if the module (or a legacy marker section) is stale
```

The config summary is a **standalone module** under `.instructions/`, included from
`AGENTS.md` with a single line:

```markdown
@.instructions/ticketry-config.md
```

`ticketry init` installs both the product manual (`.instructions/ticketry.md`) and
this config module. Prefer that over embedding marked sections into root agent files.

## `[workflow]`

The `[workflow]` table holds two optional sub-features:

| Sub-table | Doc | Purpose |
|-----------|-----|---------|
| `[[workflow.rules]]` | [workflow-rules.md](workflow-rules.md) | Block status transitions when conditions are not met |
| `[[workflow.automations]]` | [workflow-automations.md](workflow-automations.md) | Apply follow-on actions after a mutation succeeds |

Both use a shared condition vocabulary (`field`, `one_of`, `equals`, `not_equals`,
`is_set`, `is_empty`, comparison operators, etc.).

## Ticket file format

Tickets are Markdown with YAML frontmatter. Any extra frontmatter fields survive
round-trips and are queryable:

```markdown
---
id: 3f2c1a4b-...
slug: task-7
status: in-progress
title: Add rate limiting
assignee: nate
priority: high
effort: 3
labels: [backend, security]
depends_on: [task-5]
---

Implement token-bucket rate limiting on the login endpoint.
```

Query custom fields from the CLI:

```sh
ticketry list -f "effort<=3" -f "priority=high"
ticketry list -S -priority
ticketry list -c slug,title,effort
```

## Local state (not in config)

| Path | Committed? | Purpose |
|------|------------|---------|
| `.ticketry/index.db` | No | SQLite index for fast queries |
| `.ticketry/autoindex-enabled` | No | Toggle for background reindexing hooks |
| `.git/hooks/*` | No | Installed by `ticketry init`; re-run init in each clone |

Run `ticketry index` after manual ticket edits. Enable background indexing with
`ticketry autoindex on`. See [specs/indexing.md](specs/indexing.md).