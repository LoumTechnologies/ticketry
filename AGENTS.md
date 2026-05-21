## Ticketry — ticket management

This repository uses **ticketry** for ticket tracking. Tickets are Markdown files
committed to git under `work/`. A local SQLite index (`.ticketry/index.db`,
never committed) enables fast queries across branches via the `ticketry` MCP server.

### MCP tools

Use these tools to manage tickets without touching the filesystem directly.

| Tool | Key parameters | Description |
|------|---------------|-------------|
| `list_tickets` | `status`, `assignee`, `milestone`, `label`, `all_branches` | List tickets with optional filters |
| `get_ticket` | `id` | Fetch full detail for one ticket |
| `create_ticket` | `title`, `status`, `parent`, `milestones[]` | Create a ticket (auto-assigns next ID) |
| `move_ticket` | `id`, `status` | Change a ticket's status (renames the file) |
| `promote_ticket` | `id` | Advance ticket to the next status in pipeline order |
| `demote_ticket` | `id` | Move ticket back to the previous status in pipeline order |
| `delete_ticket` | `id` | Delete a ticket |
| `list_milestones` | — | List all milestones |
| `create_milestone` | `title`, `status` | Create a milestone |
| `sync` | — | Re-index all branches into the database |

### File layout

```
work/
  config.toml          ← defines valid statuses and ID prefixes
  <status>/
    task-N.md   ← top-level ticket
    task-N.M.md ← child ticket (sub-task of N)
    milestone-N.md   ← milestone
```

Valid statuses: **draft, todo, in-progress, done, blocked**
Default status for new tickets: **todo**

### ID scheme

- `task-1` — top-level ticket
- `task-1.1` — first child of `task-1`
- `task-1.1.2` — second child of `task-1.1`
- `milestone-1` — milestone

Parent is derived from the filename: the last `.N` segment is stripped.
`task-1.2` → parent `task-1`. Milestones cannot have children.

### Field ownership (hard rule)

Every field comes from **either** the file path **or** YAML frontmatter — never both.
Placing a path-derived field in frontmatter is a parse error.

| Source | Fields |
|--------|--------|
| File path | `id`, `status`, `parent_id`, `is_milestone` |
| YAML frontmatter | `title`, `assignee`, `labels`, `milestones`, `priority`, `created_at`, `updated_at` |
| Markdown body | `description` |

### Milestones

A ticket joins a milestone by listing the milestone's ID in its `milestones`
frontmatter array. One ticket can belong to multiple milestones simultaneously.
Milestones are just tickets with the `milestone-` prefix; they have a status
and a description like any other ticket.

### Workflow examples

```
# Create a task and a child sub-task
create_ticket(title="Add login page", status="todo")
create_ticket(title="Write login form HTML", parent="task-1", status="todo")

# Move work forward
move_ticket(id="task-1.1", status="in-progress")
move_ticket(id="task-1.1", status="done")

# Group tasks under a milestone
create_milestone(title="v1.0 launch")
create_ticket(title="Deploy to prod", milestones=["milestone-1"])

# Query
list_tickets(status="in-progress")
list_tickets(milestone="milestone-1")
list_tickets(all_branches=true)
```

### Keeping the index fresh

The index updates automatically when you use the CLI or MCP tools. If you move
or edit files by hand, run:

```sh
ticketry index   # current branch only
ticketry sync    # all local branches
```
