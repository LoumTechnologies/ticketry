# Markdown transclusion

Ticketry resolves standalone `@path/to/file.md` lines in ticket bodies when you
run `ticketry show` or open a ticket in the TUI. The same line convention works
in `CLAUDE.md` and `SKILL.md` so agent instruction files can pull in ticket
context without duplicating it.

```sh setup
DEMO=$(bash "$TESTDIR/_transclusion_setup.sh" 2>/dev/null) && cd "$DEMO"
```

## Syntax

A transclusion is a line that contains **only** an `@`-prefixed path (optional
surrounding whitespace). Paths are relative to the repository root.

```
@AGENTS.md
@docs/shared/acceptance-template.md
@work/task-1.task.md
```

These are **not** transclusions — they stay literal text:

```
@Sonnet take this in sprint 4
See @file.md for details
```

When `ticketry show` expands includes, ticket files (`.task.md`, `.milestone.md`,
or any file starting with YAML frontmatter) contribute **body only** — the
frontmatter is stripped so agents see the narrative, not metadata.

## Including tickets from CLAUDE.md

`ticketry init` creates `CLAUDE.md` with a single `@AGENTS.md` line. To pin
the ticket you are working on, add another standalone include:

```markdown
@AGENTS.md

## Active work

@work/task-1.task.md
```

IDEs that honor `@` file references (Cursor, Claude Code) load the referenced
files into context. `ticketry show` applies the same expansion when the include
appears inside a ticket body.

```sh test
ticketry show task-2 --plain 2>/dev/null | grep -E 'Feature works end-to-end|@Sonnet'
```

```output
  @Sonnet take this in sprint 4, target done by Friday.
  - \[ \] Feature works end-to-end
```

The `@Sonnet` mention is preserved because it is not a standalone include line.
The `@docs/shared/acceptance-template.md` include above it is expanded inline.

A ticket body can also transclude another ticket — only the body is pulled in,
not the YAML frontmatter:

```sh test
ticketry show task-4 --plain 2>/dev/null | grep -E '^slug:|Break authentication'
```

```output
slug: task-4
  Break authentication into three layers:
```

## Including tickets from SKILL.md

Skills use the same convention. A skill that should always load a specific
ticket body:

```markdown
# Active work skill

@work/task-2.task.md
```

Place the file anywhere in the repo (for example
`.cursor/skills/active-work/SKILL.md`). Reference it from your agent config the
way your IDE expects; ticketry does not manage skill discovery.

## Nested and shared snippets

Includes can chain. A ticket may `@`-reference a shared snippet, and that
snippet may `@`-reference another file. Circular includes and missing files are
replaced with bracketed markers (`[circular include: …]`,
`[missing include: …]`).

```sh test
ticketry show task-1 --plain 2>/dev/null | grep -A3 '^description:'
```

```output
description:
  ## Plan
  
  Break authentication into three layers:
```

This ticket has no `@` includes in its body, so `description:` shows the
stored Markdown as-is.

## Where includes are resolved

| Surface | Expands `@` includes? |
|---------|----------------------|
| `ticketry show` | Yes |
| TUI detail pane | Yes |
| Raw file in `$EDITOR` | No |
| `git show` / plain `cat` | No |

Edit the `@path` line in the source file; `ticketry show` renders the expanded
view.