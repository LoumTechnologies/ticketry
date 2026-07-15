# Ticketry documentation

Ticketry is a git-native ticket tracker: tickets are Markdown files with YAML
frontmatter, committed alongside your code. A local SQLite index (`.ticketry/index.db`,
never committed) enables fast queries across branches.

## Getting started

| Doc | What it covers |
|-----|----------------|
| [getting-started.md](getting-started.md) | Install, `init`, create tickets, list, show, status, dependencies |
| [configuration.md](configuration.md) | `.ticketry.toml` — statuses, prefixes, workflow rules |

## Core commands

| Doc | What it covers |
|-----|----------------|
| [commits.md](commits.md) | Trace git commits that reference a ticket slug or UUID |
| [thread.md](thread.md) | Thread Mode — multi-agent conversations via git blame |
| [transclusion.md](transclusion.md) | `@path/to/file.md` includes in ticket bodies and agent files |
| [agent-cli.md](agent-cli.md) | Agent-ergonomic flags — `--json`, body-at-creation, `edit --title`/`--body-file`, `plan apply`, `decision`/`doc` types |

## Configuration and workflow

| Doc | What it covers |
|-----|----------------|
| [workflow-rules.md](workflow-rules.md) | Declarative transition guards in `.ticketry.toml` |
| [workflow-automations.md](workflow-automations.md) | Reactive follow-on actions after ticket mutations |
| [ticket-types.md](ticket-types.md) | Custom ticket types, hierarchy, relations, field schemas |

## Agent integration

| Doc | What it covers |
|-----|----------------|
| [mcp-setup.md](mcp-setup.md) | Configure `ticketry-mcp` for Claude Code, Cursor, and other MCP clients |
| `.instructions/ticketry.md` | Product manual for agents — written by `ticketry init` |
| `.instructions/ticketry-config.md` | Config-derived agent summary — regenerate with `ticketry agents --output` |
| `AGENTS.md` (repo root) | Repo-specific notes + `@.instructions/…` include lines |

## Internal specifications

| Doc | What it covers |
|-----|----------------|
| [specs/indexing.md](specs/indexing.md) | How the SQLite index is built and updated |
| [specs/branch-awareness.md](specs/branch-awareness.md) | Cross-branch ticket state requirements |

## Maintainer notes

| Doc | What it covers |
|-----|----------------|
| [executable-docs-notes.md](executable-docs-notes.md) | Lessons from building cram + VHS executable docs |

Annotated docs under `docs/` generate cram integration tests (`.t` files). Run
`just docs` to verify them, or `exedocs check docs/<name>.md` when
[exedocs](https://github.com/loumtech/exedocs) is installed.
