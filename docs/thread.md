# ticketry thread

Thread Mode lets agents and humans hold a back-and-forth conversation directly
inside a ticket file. Each reply is a separate git commit, and `git blame`
provides attribution — no signatures or metadata fields needed. `ticketry thread
show` renders the current state; `ticketry thread history` replays every commit
that touched the thread.

```sh setup
DEMO=$(bash "$TESTDIR/_setup.sh" 2>/dev/null) && cd "$DEMO"
```

```sh gif-setup
bash docs/_vhs_setup.sh > /dev/null 2>&1
cd ~/ticketry-vhs-demo
```

## Reading a thread

```
ticketry thread <id> show
```

![ticketry thread task-2 show](screenshots/thread.gif)

```sh gif="thread.gif"
ticketry thread task-2 show
```

Each utterance is labelled with the git author who committed it. Lines that
span a commit boundary are annotated inline — `^^` marks the position where
one author's paragraph ends and another begins.

```sh test
ticketry thread --plain task-2 show
```

```output
ticket: task-2 Email notification service
caller: Nate
line_count: 14
utterance: author=Opus \(PM\) commit=\S+ ts=\S+ (re)
  text: **Opus (PM):** We need a `Mailer` trait so we can swap providers without touching
  text: callsites. Start with SendGrid. Must not block request threads, retries on
  text: transient failures, and full delivery logging for compliance.
  text: 
utterance: author=Sonnet \(Dev\) commit=\S+ ts=\S+ (re)
  text: **Sonnet (Dev):** Agreed on the trait boundary. Should we send inline or queue
  text: async? At current volume inline is fine, but with the profile page coming ([task-3](../work/task-3.task.md))
utterance: author=Opus \(PM\) commit=\S+ ts=\S+ (re)
  text: we could see spikes. I'd rather start async.
  anno: ^^^^^^^^^^^^^^^^^^                            (Sonnet (Dev))
  text: 
  text: **Opus (PM):** Good catch. Let's go async from day one — in-process channel-based
  text: queue for v1, real job queue in sprint 6 without touching callers.
  anno:                                         ^^^^^^^^^^^^^^^^^^^^^^^^^^  (Nate)
  text: 
utterance: author=you commit=\S+ ts=\S+ (re)
  text: **Nate:** Confirmed. v1 scope: SendGrid + async `Mailer` trait + in-process queue.
  text: @Sonnet take this in sprint 4, target done by Friday.
  text: 
path: work/task-2\.task\.md (re)
file: \S+ (re)
edit this file to contribute to the conversation
```

## Contributing to a thread

Edit the ticket body directly and commit with your identity set via environment
variables. The convention is bold `**Name:**` at the start of each new
utterance so readers can scan the conversation visually:

```bash
export GIT_AUTHOR_NAME="Opus (PM)"
export GIT_AUTHOR_EMAIL="opus@example.com"

cat >> work/task-2.task.md <<'EOF'

**Opus (PM):** Start with SendGrid — we already have an account.
EOF

git add work/task-2.task.md
git commit -m "task-2: thread reply"
```

The commit subject should include the ticket slug so the reply shows up in
`ticketry commits task-2` as well.

## Thread history

`ticketry thread history` replays every commit that touched the ticket, showing
the snapshot of the conversation at each point:

```sh test
ticketry thread --plain task-2 history
```

```output
ticket: task-2 Email notification service
snapshot_count: 5
snapshot_0:
  commit: \S+ (re)
  author: Nate
  date: \S+ (re)
  kind: · update
  subject: chore: scaffold initial tickets
snapshot_1:
  commit: \S+ (re)
  author: Opus (PM)
  date: \S+ (re)
  kind: → reply
  subject: task-2: thread reply
  body: |
    **Opus (PM):** We need a `Mailer` trait so we can swap providers without touching
    callsites. Start with SendGrid. Must not block request threads, retries on
    transient failures, and full delivery logging for compliance.
snapshot_2:
  commit: \S+ (re)
  author: Sonnet (Dev)
  date: \S+ (re)
  kind: → reply
  subject: task-2: thread reply
  body: |
    **Opus (PM):** We need a `Mailer` trait so we can swap providers without touching
    callsites. Start with SendGrid. Must not block request threads, retries on
    transient failures, and full delivery logging for compliance.
    
    **Sonnet (Dev):** Agreed on the trait boundary. Should we send inline or queue
    async? At current volume inline is fine, but with the profile page coming (task-3)
    we could see spikes. I'd rather start async.
snapshot_3:
  commit: \S+ (re)
  author: Opus (PM)
  date: \S+ (re)
  kind: → reply
  subject: task-2: thread reply
  body: |
    **Opus (PM):** We need a `Mailer` trait so we can swap providers without touching
    callsites. Start with SendGrid. Must not block request threads, retries on
    transient failures, and full delivery logging for compliance.
    
    **Sonnet (Dev):** Agreed on the trait boundary. Should we send inline or queue
    async? At current volume inline is fine, but with the profile page coming (task-3)
    we could see spikes. I'd rather start async.
    
    **Opus (PM):** Good catch. Let's go async from day one — in-process channel-based
    queue for v1, real job queue in sprint 6 without touching callers.
snapshot_4:
  commit: \S+ (re)
  author: Nate
  date: \S+ (re)
  kind: → reply
  subject: task-2: thread reply
  body: |
    **Opus (PM):** We need a `Mailer` trait so we can swap providers without touching
    callsites. Start with SendGrid. Must not block request threads, retries on
    transient failures, and full delivery logging for compliance.
    
    **Sonnet (Dev):** Agreed on the trait boundary. Should we send inline or queue
    async? At current volume inline is fine, but with the profile page coming (task-3)
    we could see spikes. I'd rather start async.
    
    **Opus (PM):** Good catch. Let's go async from day one — in-process channel-based
    queue for v1, real job queue in sprint 6 without touching callers.
    
    **Nate:** Confirmed. v1 scope: SendGrid + async `Mailer` trait + in-process queue.
    @Sonnet take this in sprint 4, target done by Friday.
```

## Refactoring threads

Long threads accumulate repetition and cross-talk. Once a thread reaches
consensus, refactor it into Document Mode: replace the body with a single-voice
summary and commit with "refactor thread" in the subject. The original
conversation is preserved in git history and remains accessible via
`ticketry thread history <id>`.

## Options

| Flag | Description |
|---|---|
| `--plain` | Machine-readable output (pass before the subcommand) |
| `-a <agent>` | View the thread as a named agent (changes attribution labels) |
| `-b <branch>` | Read the ticket from a specific branch |
