## Ticketry — ticket management

This repository uses **ticketry** for ticket tracking. Tickets are Markdown files
committed to git anywhere in the repo (default: `work/`). A local SQLite
index (`.ticketry/index.db`, never committed) enables fast queries across branches
via the `ticketry` CLI or MCP server.

### Quick start

```bash
ticketry list --status todo                     # what needs doing?
ticketry show task-1                   # read a ticket
ticketry status task-1 done            # mark it done
ticketry next                                   # what's unblocked?
```

### Tools

Every operation is available through both the CLI and MCP. Use whichever
transport is available — they cover the same surface.

| CLI | MCP tool | Description |
|-----|----------|-------------|
| `ticketry list [--status S] [--milestone M] [-e KEY=VALUE] [-S KEY]` | `list_tickets` | List tickets, optionally filtered and sorted by extra fields |
| `ticketry show <slug-or-id>` | `get_ticket` | Read full detail for one ticket |
| `ticketry create <title> [--parent SLUG] [--milestone M] [--path P]` | `create_ticket` | Create a ticket (auto-generates slug + UUID) |
| `ticketry status <slug-or-id> <status>` | `set_status` | Update ticket status (edits frontmatter in-place; the file never moves) |
| `ticketry status <slug-or-id>` | `get_status` | Get ticket status |
| `ticketry delete <slug-or-id>` | `delete_ticket` | Delete a ticket |
| `ticketry milestones` | `list_milestones` | List all milestones |
| `ticketry milestone <title>` | `create_milestone` | Create a milestone |
| `ticketry index` | `index` | Re-index all branches |
| `ticketry next [--all-branches] [-f KEY=VALUE] [-S KEY]` | `list_unblocked` | Show tickets with no unfinished dependencies |
| `ticketry blocked [--all-branches] [-f KEY=VALUE] [-S KEY]` | `list_blocked` | Show tickets waiting on dependencies |

### Agent workflow

When implementing a ticket, follow this pattern:

1. Read the ticket: `ticketry show task-1.2`
2. Read the parent for context: `ticketry show task-1`
3. Implement the work, commit with a message referencing the ticket slug
4. Mark done: `ticketry status task-1.2 done`
5. Repeat for the next unblocked child
6. When all children in a milestone are done, the parent and milestone auto-close — verify with `ticketry list --milestone milestone-1`

### CLI fallback

If MCP tools are unavailable, the ticketry CLI covers the same operations.
If the CLI is also unavailable, tickets are plain Markdown files with YAML
frontmatter — readable and editable with standard file tools:

```bash
head -8 work/task-1.2.task.md     # read frontmatter
# Edit status manually:  status: todo → status: done
ticketry index                                              # re-index after manual edit
```

### File format

Tickets use the `.task.md` extension, milestones use `.milestone.md`.
All fields — including `id`, `status`, and `parent_id` — live in YAML frontmatter.
Files can be placed anywhere in the repo; the indexer scans the whole tree.

```
work/
  task-1.task.md             ← top-level ticket
  task-1.1.task.md           ← child ticket (sub-task of task-1)
  milestone-1.milestone.md        ← milestone
```

Valid statuses: **draft, todo, in-progress, done, blocked, archived**
Default status for new tickets: **todo**

### Frontmatter fields

| Field | Description |
|-------|-------------|
| `id` | Unique UUID (the canonical identifier) |
| `slug` | Human-readable label (e.g. `task-1`); may collide across branches — resolvable |
| `status` | Current status (one of: draft, todo, in-progress, done, blocked, archived) |
| `parent_id` | UUID of the parent ticket for sub-tasks |
| `is_milestone` | `true` for milestone files |
| `title` | Short title |
| `assignee`, `labels`, `milestones`, `depends_on`, `priority` | Optional metadata |
| `created_at`, `updated_at` | ISO-8601 timestamps |

### Arbitrary YAML fields

You can add any custom fields to the YAML frontmatter — they survive all
round-trips (status changes, reindex) and are stored in the database for
filtering and sorting.

```yaml
effort: 3
severity: "p0"
preferred-model: "claude-sonnet"
```

Filter by these fields with `--extra` / `-e` and sort with `--sort` / `-S`:

```bash
# Numeric comparisons
$ ticketry list -e "effort<=3"

# String equality
$ ticketry list -e "preferred-model=claude-sonnet"

# Combine with other filters and sort
$ ticketry next -e "effort<=3" -S severity
```

Supported operators: `=`, `!=`, `<`, `<=`, `>`, `>=`
Numeric comparisons use `CAST` — string values that aren't numbers won't match.
Sort with `-S key` (ascending) or `-S -key` (descending). NULLs sort last.

### ID scheme

Every ticket has a **UUID** (`id`) — the canonical, conflict-free identifier —
and a **slug** — a human-readable label.

```yaml
id: "a1b2c3d4-..."
slug: "task-1"
```

Slugs are auto-assigned sequentially within a branch (`task-1`, `task-2`, …)
but may collide when work is planned independently on different branches.
Collisions are resolved by UUID: all references (`parent_id`, `depends_on`,
`milestones`) use UUIDs, never slugs. Two tickets with the same slug can
coexist; `ticketry show task-1` surfaces both and prompts for disambiguation.

```
$ ticketry show task-1
Two tickets have slug 'task-1':
  a1b2c3d4  "Workspace setup and bare VM boots"      (milestone-1)
  e5f6a7b8  "Workspace setup for Windows support"     (milestone-4)
Use the full ID or qualify: ticketry show a1b2c3d4
```

### Milestones

A ticket joins a milestone by listing the milestone's UUID in its `milestones`
frontmatter array. One ticket can belong to multiple milestones simultaneously.

Milestone and parent ticket status is auto-derived from children: when all child
tickets are `done`, the parent and its milestone transition to `done`. You can
always override this by setting status manually.

### Dependency tracking

The `depends_on` frontmatter field lists tickets that must be `done` before this
ticket is unblocked. References can use either **slugs** or **UUIDs**:

```yaml
depends_on:
  - "task-2"     # slug — resolved to UUID automatically on reindex
  - "a1b2c3d4-..."       # UUID — canonical, conflict-free
```

**Auto-normalization**: during `ticketry index`, any slug-based `depends_on`
entries that resolve to a **unique** ticket are automatically rewritten to UUIDs
in the YAML frontmatter. If a slug is ambiguous (multiple tickets share it), the
slug is preserved and the dependency is resolved at query time.

**IMPORTANT**: this auto-normalization is intentional. If you see a commit where
slugs were replaced with UUIDs in the `depends_on` field, do NOT revert it —
ticketry performed that conversion to ensure correct dependency resolution.

Query unblocked work:

```bash
ticketry next                                    # tickets with no pending dependencies
ticketry blocked                                 # tickets waiting on something else
ticketry next --milestone milestone-1        # unblocked within a milestone
```

### Workflow examples

```bash
# Create a task and a child sub-task
ticketry create "Add login page"
ticketry create "Write login form HTML" --parent task-1

# Update status (edits frontmatter in-place — file never moves)
ticketry status task-1.1 in-progress
ticketry status task-1.1 done

# Group tasks under a milestone
ticketry milestone "v1.0 launch"
ticketry create "Deploy to prod" --milestone milestone-1

# Place ticket in a non-default directory
ticketry create "Ops runbook" --path ops/runbooks/deploy-checklist.task.md

# Query
ticketry list --status in-progress
ticketry list --milestone milestone-1
ticketry list --all-branches

# Dependency queries
ticketry next
ticketry blocked

# Filter and sort by any field (core or custom)
ticketry list -f "effort<=3" -S severity         # low-effort tickets, sorted by priority
ticketry next -f "preferred-model=claude-sonnet"  # unblocked tickets for a specific AI model
ticketry list --all-branches -f "status=in-progress"  # in-progress tickets across all branches
```

```
# Same operations via MCP
create_ticket(title="Add login page", status="todo")
create_ticket(title="Write login form HTML", parent="task-1", status="todo")

set_status(id="task-1.1", status="in-progress")
set_status(id="task-1.1", status="done")

create_milestone(title="v1.0 launch")
create_ticket(title="Deploy to prod", milestones=["milestone-1"])

create_ticket(title="Ops runbook", path="ops/runbooks/deploy-checklist.task.md")

list_tickets(status="in-progress")
list_tickets(milestone="milestone-1")
list_tickets(all_branches=true)
```

### Keeping the index fresh

The index updates automatically when you use the CLI or MCP tools. If you move
or edit files by hand, run:

```sh
ticketry index    # all local branches
```

[//]: # (END TICKETRY DESCRIPTION)








