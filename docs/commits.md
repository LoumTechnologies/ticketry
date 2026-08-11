# ticketry commits

`ticketry commits` scans git history for commits that reference a ticket slug or
UUID. Use it to trace what work was done for a ticket without needing a
ticket-per-branch workflow — just include the slug anywhere in the subject line.

```sh setup
DEMO=$(bash "$TESTDIR/_setup.sh" 2>/dev/null) && cd "$DEMO"
```

```sh gif-setup
bash docs/_vhs_setup.sh > /dev/null 2>&1
cd ~/ticketry-vhs-demo
```

## Usage

```
ticketry commits <slug-or-id> [<slug-or-id>...]
```

The command searches all branches by default and renders an ASCII graph showing
where matching commits sit relative to merges and unrelated work.

![ticketry commits task-1](screenshots/commits.gif)

```sh gif="commits.gif"
ticketry commits task-1
```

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

```sh test
ticketry commits task-1 --plain
```

```output
ticket_count: 1
ticket: \S+ task-1 Add user authentication (re)
commit_count: 6
\S+  Nate  \S+  task-3 task-1: scaffold profile page with auth integration (re)
\S+  Nate  \S+  Merge branch 'feature/auth' into master (re)
\S+  Nate  \S+  task-1: wire up JWT middleware and route extractors (re)
\S+  Nate  \S+  task-1: add password hashing and JWT spec (re)
\S+  Nate  \S+  task-1: scaffold auth module (re)
\S+  Nate  \S+  chore: scaffold initial tickets (re)
```

```sh test
ticketry commits task-3 --plain
```

```output
ticket_count: 1
ticket: \S+ task-3 User profile page (re)
commit_count: 3
\S+  Nate  \S+  task-3: add avatar upload and activity feed spec (re)
\S+  Nate  \S+  task-3 task-1: scaffold profile page with auth integration (re)
\S+  Nate  \S+  chore: scaffold initial tickets (re)
unmerged_branch: feature/profile  count:1  worktree:
```

## Querying multiple tickets

Pass more than one slug to get a combined, deduplicated view:

```sh test
ticketry commits task-1 task-3 --plain
```

```output
ticket_count: 2
ticket: \S+ task-1 Add user authentication (re)
ticket: \S+ task-3 User profile page (re)
commit_count: 7
\S+  Nate  \S+  task-3: add avatar upload and activity feed spec (re)
\S+  Nate  \S+  task-3 task-1: scaffold profile page with auth integration (re)
\S+  Nate  \S+  Merge branch 'feature/auth' into master (re)
\S+  Nate  \S+  task-1: wire up JWT middleware and route extractors (re)
\S+  Nate  \S+  task-1: add password hashing and JWT spec (re)
\S+  Nate  \S+  task-1: scaffold auth module (re)
\S+  Nate  \S+  chore: scaffold initial tickets (re)
unmerged_branch: feature/profile  count:1  worktree:
```

## Options

| Flag | Description |
|---|---|
| `--plain` | Machine-readable output (no colour, no graph) |
| `--no-merges` | Hide merge commits, show only ticket-matched commits |
| `-b <branch>` | Limit to a specific branch |
| `-n <n>` | Limit to the most recent `n` commits |

## Worktree status for branches

When the graph shows local branch tips or a bottom summary of unmerged work,
each branch name is annotated with its git worktree checkout status. Active
worktrees show the path; branches with no linked worktree are marked explicitly.

Rich output appends `[worktree: /path]` or `[no worktree]` to branch labels:

```
feature/profile [no worktree] (1 commit not yet merged to master)
```

In `--plain` mode, unmerged branches are listed after the commit lines (only
when there is unmerged branch work to report):

```sh test
ticketry commits task-3 --plain | grep '^unmerged_branch:'
```

```output
unmerged_branch: feature/profile  count:1  worktree:
```

When a branch is checked out in a worktree, `worktree:` carries the full path
reported by `git worktree list --porcelain`. An empty `worktree:` value means
the branch has no active worktree locally.

## Scripting

`--plain` output is stable and easy to parse:

```
ticketry commits task-1 --plain | grep '^commit_count:'
```
