Create a throw-away repo with a realistic commit history.

  $ DEMO=$(bash "$TESTDIR/_setup.sh" 2>/dev/null) && cd "$DEMO"

`ticketry commits` scans git history for commits that reference a ticket slug or
UUID.  Use it to trace what work was done for a ticket without needing a
ticket-per-branch workflow.

  $ ticketry commits task-1 --plain
  ticket_count: 1
  ticket: \S+ task-1 Add user authentication (re)
  commit_count: 6
  \S+  Nate  \S+  task-3 task-1: scaffold profile page with auth integration (re)
  \S+  Nate  \S+  Merge branch 'feature/auth' into master (re)
  \S+  Nate  \S+  task-1: wire up JWT middleware and route extractors (re)
  \S+  Nate  \S+  task-1: add password hashing and JWT spec (re)
  \S+  Nate  \S+  task-1: scaffold auth module (re)
  \S+  Nate  \S+  chore: scaffold initial tickets (re)

The commit `task-3 task-1: scaffold profile page with auth integration` references
both task-1 and task-3 — so it shows up under both tickets.

  $ ticketry commits task-3 --plain
  ticket_count: 1
  ticket: \S+ task-3 User profile page (re)
  commit_count: 3
  \S+  Nate  \S+  task-3: add avatar upload and activity feed spec (re)
  \S+  Nate  \S+  task-3 task-1: scaffold profile page with auth integration (re)
  \S+  Nate  \S+  chore: scaffold initial tickets (re)

You can query multiple tickets at once.

  $ ticketry commits task-1 task-3 --plain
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
