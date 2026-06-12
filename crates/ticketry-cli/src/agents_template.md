## Ticketry — ticket management

Tickets are Markdown files with YAML frontmatter, committed to git
(default: `{{default_location}}/`). A SQLite index (`.ticketry/index.db`,
never committed) enables fast queries across branches.

### Core commands

```
ticketry new "title"                        # create a ticket
ticketry list --status todo                 # list tickets (-s/-a/-m/-l/-f filters)
ticketry show <slug-or-id>                  # show a ticket (--plain for scripts)
ticketry promote <id>                       # advance to next status
ticketry demote <id>                        # move back to previous status
ticketry next                               # unblocked tickets
ticketry search <keyword>                   # search titles/descriptions
ticketry board                              # kanban view
```

Append `--help` to any command for full flag reference.

MCP tools mirror CLI names: `list` → `list_tickets`, `next` → `next`,
`search` → `search`, `board` → `board`, `index` → `index`. Use the
MCP `describe` helper to inspect parameters.

### Key concepts

- **IDs are UUIDs** (canonical), **slugs are labels** (`{{id_prefix}}-42`). Use either.
- **Status lifecycle**: {{statuses}}.
  Prefer `promote`/`demote` over `status <id> <name>` — you don't need to
  know the next status name.
- **Dependencies**: `ticketry new --depends-on <slug>`. `ticketry next`
  shows unblocked work, `ticketry blocked` shows waiting work.
- **Milestones**: `ticketry milestone new "title"`, then
  `ticketry new --milestone <slug>` to add tickets.
- **Custom fields**: any YAML frontmatter fields survive round-trips.
  Filter with `-f key=value`, sort with `-S key`.
- **Manual edits**: if you edit a ticket file directly, run `ticketry index`.

[//]: # (END TICKETRY DESCRIPTION)
