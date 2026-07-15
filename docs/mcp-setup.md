# Configuring Claude Code with the ticketry MCP server

## 1. Install the MCP server binary

From the ticketry repository root:

```sh
cargo install --path crates/ticketry-mcp
```

This installs `ticketry-mcp` to `~/.cargo/bin/ticketry-mcp`.

## 2. Add the server to Claude Code

### Option A — CLI (recommended)

```sh
# Project-level (stored in .claude/settings.json, checked in)
claude mcp add ticketry ticketry-mcp

# User-level (stored in ~/.claude/settings.json, applies everywhere)
claude mcp add --scope user ticketry ticketry-mcp
```

### Option B — Edit settings.json directly

**Project-level** (`.claude/settings.json` in the repo root):

```json
{
  "mcpServers": {
    "ticketry": {
      "command": "ticketry-mcp"
    }
  }
}
```

**User-level** (`~/.claude/settings.json`):

```json
{
  "mcpServers": {
    "ticketry": {
      "command": "ticketry-mcp"
    }
  }
}
```

> The server reads the git repo by walking up from the working directory, so no
> explicit `cwd` is needed as long as Claude Code is opened inside a ticketry repo.

## 3. Initialize ticketry in your repo

```sh
cd your-project
ticketry init   # creates work/, .instructions/, AGENTS.md include lines, CLAUDE.md
ticketry index  # builds the SQLite index from the current branch
```

`ticketry init` writes agent instruction modules under `.instructions/` and adds
`@.instructions/…` include lines to `AGENTS.md`, with `CLAUDE.md` pointing at
`@AGENTS.md`. Commit those files so every contributor — human and AI — gets the
same context.

## 4. Verify the server is connected

In Claude Code, run:

```
/mcp
```

You should see `ticketry` listed with status **connected**. You can then ask
Claude to list tickets, create tasks, move tickets between statuses, etc.

## Available MCP tools

| Tool | Description |
|------|-------------|
| `list_tickets` | List tickets with optional filters |
| `get_ticket` | Fetch a single ticket by ID |
| `create_ticket` | Create a new ticket |
| `move_ticket` | Change a ticket's status |
| `delete_ticket` | Delete a ticket |
| `list_milestones` | List all milestones |
| `create_milestone` | Create a new milestone |
| `sync` | Re-index all branches into the database |

## Troubleshooting

**"Cannot find work/config.toml"** — Run `ticketry init` in the repo root first.

**Server not listed in `/mcp`** — Confirm `ticketry-mcp` is on your PATH:
```sh
which ticketry-mcp
```
If not found, re-run `cargo install --path crates/ticketry-mcp` and ensure
`~/.cargo/bin` is in your `PATH`.

**Stale index** — If tickets were added/moved outside the CLI (e.g. by hand or
via git checkout), run `ticketry index` (current branch) or `ticketry sync`
(all branches) to rebuild the SQLite index.
