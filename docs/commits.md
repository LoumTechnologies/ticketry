# ticketry commits

`ticketry commits` scans git history for commits that reference a ticket slug or
UUID. Use it to trace what work was done for a ticket without needing a
ticket-per-branch workflow — just include the slug anywhere in the subject line.

![ticketry commits task-1](commits.gif)

## Usage

```
ticketry commits <slug-or-id> [<slug-or-id>...]
```

The command searches all branches by default and renders an ASCII graph showing
where matching commits sit relative to merges and unrelated work.

## Commit message convention

Slugs can appear anywhere in the subject line — prefix, suffix, or inline:

```
git commit -m "task-1: scaffold auth module"
git commit -m "feat(auth): implement login (task-1)"
git commit -m "task-3 task-1: scaffold profile page with auth integration"
```

When a commit references multiple slugs, it shows up under each of them.

## Cross-references

A commit that mentions more than one ticket appears under all of them:

```
$ ticketry commits task-1 --plain
ticket_count: 1
ticket: <uuid> task-1 Add user authentication
commit_count: 6
<hash>  Nate  <date>  task-3 task-1: scaffold profile page with auth integration
<hash>  Nate  <date>  Merge branch 'feature/auth' into master
<hash>  Nate  <date>  task-1: wire up JWT middleware and route extractors
<hash>  Nate  <date>  task-1: add password hashing and JWT spec
<hash>  Nate  <date>  task-1: scaffold auth module
<hash>  Nate  <date>  chore: scaffold initial tickets

$ ticketry commits task-3 --plain
ticket_count: 1
ticket: <uuid> task-3 User profile page
commit_count: 3
<hash>  Nate  <date>  task-3: add avatar upload and activity feed spec
<hash>  Nate  <date>  task-3 task-1: scaffold profile page with auth integration
<hash>  Nate  <date>  chore: scaffold initial tickets
```

## Querying multiple tickets

Pass more than one slug to get a combined, deduplicated view:

```
$ ticketry commits task-1 task-3 --plain
ticket_count: 2
ticket: <uuid> task-1 Add user authentication
ticket: <uuid> task-3 User profile page
commit_count: 7
...
```

## Options

| Flag | Description |
|---|---|
| `--plain` | Machine-readable output (no colour, no graph) |
| `--no-merges` | Hide merge commits, show only ticket-matched commits |
| `-b <branch>` | Limit to a specific branch |
| `-n <n>` | Limit to the most recent `n` commits |

## Scripting

`--plain` output is stable and easy to parse:

```sh
ticketry commits task-1 --plain | grep '^commit_count:'
```
