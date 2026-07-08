#!/usr/bin/env bash
# Shared setup for docs tests and VHS recordings.
# Creates a self-contained demo repo with tickets and a realistic commit history.
#
# Usage (cram):
#   DEMO=$(bash "$TESTDIR/_setup.sh" 2>/dev/null)
#
# Usage (VHS / manual):
#   DEMO=~/ticketry-demo bash docs/_setup.sh
#   cd ~/ticketry-demo
#
# Prints the DEMO path to stdout. Progress goes to stderr.
set -euo pipefail

DEMO="${DEMO:-$(mktemp -d)}"

log() { echo "==> $*" >&2; }
t()   { ticketry --dir "$DEMO" "$@"; }
g()   { git -C "$DEMO" "$@"; }
gc()  { g commit -q --no-verify "$@"; }

log "Initialising git repo at $DEMO"
git init -q -b master "$DEMO"
g config user.name  "Nate"
g config user.email "nate@loumtechnologies.com"
gc --allow-empty -m "init"

log "ticketry init"
(cd "$DEMO" && ticketry init) >/dev/null 2>&1
# Disable background autoindexing: the detached reindexers spawned by every
# demo commit race the `ticketry fix` step below under load (task-175), and
# this setup does an explicit `ticketry index` at the end anyway.
(cd "$DEMO" && ticketry autoindex off) >/dev/null
# Drop the scaffolded body templates so demo tickets start with empty bodies —
# this setup appends each ticket's body by hand, and a default-type template
# would otherwise prepend "## Context / ## Approach" to every ticket.
rm -f "$DEMO"/.ticketry/templates/*.md
g add -A && gc -m "chore: ticketry init"

log "Creating tickets"
(cd "$DEMO" && ticketry new "Add user authentication")           >/dev/null  # task-1
(cd "$DEMO" && ticketry new "Email notification service")        >/dev/null  # task-2
(cd "$DEMO" && ticketry new "User profile page" \
  --depends-on task-1)                                           >/dev/null  # task-3
g add -A && gc -m "chore: scaffold initial tickets"

# ── feature/auth ──────────────────────────────────────────────────────────────
# Branch/merge commit history — docs/commits.md and docs/agent-cli.md cram
# expectations match these exact subjects and slug placements.
log "Building feature/auth commit history"
g checkout -q -b feature/auth

cat >> "$DEMO/work/task-1.task.md" <<'EOF'

## Plan

Break authentication into three layers:
- Transport: HTTPS only, HSTS headers
- Session: stateless JWT, 1-hour expiry, refresh tokens
- Identity: email + password for v1, OAuth2 in v2
EOF
g add work/task-1.task.md && gc -m "task-1: scaffold auth module"

echo "# myapp" > "$DEMO/README.md"
g add README.md && gc -m "docs: add README placeholder"

cat >> "$DEMO/work/task-1.task.md" <<'EOF'

## Acceptance Criteria

- [ ] Passwords hashed with argon2id (min work factor 19)
- [ ] JWT signed with RS256, verified on every request
- [ ] Refresh tokens stored server-side with 7-day TTL
- [ ] Rate-limit login endpoint: 5 attempts per minute per IP
EOF
g add work/task-1.task.md && gc -m "task-1: add password hashing and JWT spec"

mkdir -p "$DEMO/src"
echo 'fn main() { println!("hello"); }' > "$DEMO/src/main.rs"
g add src/main.rs && gc -m "chore: add main entrypoint stub"

cat >> "$DEMO/work/task-1.task.md" <<'EOF'

## Notes

Middleware order matters: rate limiter → JWT verify → route handler.
EOF
g add work/task-1.task.md && gc -m "task-1: wire up JWT middleware and route extractors"

log "Merging feature/auth into master"
g checkout -q master
g merge -q --no-ff feature/auth -m "Merge branch 'feature/auth' into master"

echo "# Ticketry Demo" > "$DEMO/NOTICE"
g add NOTICE && gc -m "chore: add NOTICE file"

# ── feature/profile (unmerged) ────────────────────────────────────────────────
# Unmerged-branch demo state — docs/commits.md's unmerged_branch expectations
# depend on this branch staying unmerged with exactly these commits.
log "Building feature/profile commit history (unmerged)"
g checkout -q -b feature/profile

cat >> "$DEMO/work/task-3.task.md" <<'EOF'

## Plan

Wire profile page to the auth system from task-1.
EOF
g add work/task-3.task.md && gc -m "task-3 task-1: scaffold profile page with auth integration"

cat >> "$DEMO/work/task-3.task.md" <<'EOF'

## Acceptance Criteria

- [ ] Avatar upload (JPEG/PNG, max 2 MB, resized to 256×256)
- [ ] Display name editable (max 64 chars)
EOF
g add work/task-3.task.md && gc -m "task-3: add avatar upload and activity feed spec"

g checkout -q master

# ── Thread conversation on task-2 ─────────────────────────────────────────────
# Thread conversation setup — see docs/thread.md (and thread_show in
# docs/agent-cli.md); their cram expectations match these exact authors,
# utterances, and commit order.
log "Building thread conversation on task-2"
TICKET_FILE="work/task-2.task.md"

thread_commit() {
  local name="$1" email="$2" msg="$3"
  GIT_AUTHOR_NAME="$name"    GIT_AUTHOR_EMAIL="$email" \
  GIT_COMMITTER_NAME="$name" GIT_COMMITTER_EMAIL="$email" \
  git -C "$DEMO" commit -q --no-verify -m "$msg"
}

cat >> "$DEMO/$TICKET_FILE" <<'EOF'

**Opus (PM):** We need a `Mailer` trait so we can swap providers without touching
callsites. Start with SendGrid. Must not block request threads, retries on
transient failures, and full delivery logging for compliance.
EOF
g add "$TICKET_FILE" && thread_commit "Opus (PM)" "opus@example.com" "task-2: thread reply"

cat >> "$DEMO/$TICKET_FILE" <<'EOF'

**Sonnet (Dev):** Agreed on the trait boundary. Should we send inline or queue
async? At current volume inline is fine, but with the profile page coming (task-3)
we could see spikes. I'd rather start async.
EOF
g add "$TICKET_FILE" && thread_commit "Sonnet (Dev)" "sonnet@example.com" "task-2: thread reply"

cat >> "$DEMO/$TICKET_FILE" <<'EOF'

**Opus (PM):** Good catch. Let's go async from day one — in-process channel-based
queue for v1, real job queue in sprint 6 without touching callers.
EOF
g add "$TICKET_FILE" && thread_commit "Opus (PM)" "opus@example.com" "task-2: thread reply"

cat >> "$DEMO/$TICKET_FILE" <<'EOF'

**Nate:** Confirmed. v1 scope: SendGrid + async `Mailer` trait + in-process queue.
@Sonnet take this in sprint 4, target done by Friday.
EOF
g add "$TICKET_FILE" && thread_commit "Nate" "nate@loumtechnologies.com" "task-2: thread reply"

# Loud on purpose: if fix or index fails, the whole setup must fail (set -e)
# rather than hand cram a demo with unnormalized refs — a swallowed failure
# here previously surfaced as flaky BARE_TICKET_REFS warnings (task-175).
log "Resolving bare ticket references"
(cd "$DEMO" && ticketry fix) >/dev/null

log "Indexing"
(cd "$DEMO" && ticketry index) >/dev/null

echo "$DEMO"
