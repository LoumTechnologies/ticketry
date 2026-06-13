#!/usr/bin/env bash
# Creates a self-contained demo ticketry repo at ~/ticketry-demo for asciinema recording.
#
# Usage:
#   bash tests/demo_setup.sh
#
# After it finishes, cd into ~/ticketry-demo and record with asciinema:
#   asciinema rec --overwrite demo-commits.cast
#   ticketry commits task-1
#   ^D
#   asciinema rec --overwrite demo-thread.cast
#   ticketry thread show task-2
#   ^D
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
TICKETRY="$REPO_ROOT/target/release/ticketry"
DEMO="$HOME/ticketry-demo"

if [ ! -f "$TICKETRY" ]; then
  echo "error: $TICKETRY not found — run 'cargo build --release' first" >&2
  exit 1
fi

# Make the built binary available to pre-commit hooks spawned by git
export PATH="$REPO_ROOT/target/release:$PATH"
export FORCE_COLOR=1

echo "==> Cleaning up previous demo at $DEMO"
rm -rf "$DEMO"
mkdir -p "$DEMO"

# ── Helper: run ticketry in the demo repo ─────────────────────────────────────
t() { (cd "$DEMO" && "$TICKETRY" "$@"); }

# ── Helper: run git in the demo repo ─────────────────────────────────────────
g() { (cd "$DEMO" && git "$@"); }

# ── Helper: commit as a specific agent ───────────────────────────────────────
agent_commit() {
  local name="$1" email="$2" msg="$3"
  (
    cd "$DEMO"
    GIT_AUTHOR_NAME="$name" GIT_AUTHOR_EMAIL="$email" \
    GIT_COMMITTER_NAME="$name" GIT_COMMITTER_EMAIL="$email" \
    git commit -q --no-verify -m "$msg"
  )
}

# ── Init repo ─────────────────────────────────────────────────────────────────
echo "==> Initialising git repo"
cd "$DEMO"
git init -q -b master
git config user.name "Nate"
git config user.email "nate@loumtechnologies.com"
git commit --allow-empty -q --no-verify -m "init"

echo "==> Running ticketry init"
t init >/dev/null

git add -A
git commit -q --no-verify -m "chore: ticketry init"

# ── Create tickets ─────────────────────────────────────────────────────────────
echo "==> Creating tickets"

t new "Add user authentication" >/dev/null           # task-1
t new "Email notification service" >/dev/null        # task-2
t new "User profile page" --depends-on task-1 >/dev/null  # task-3

git add -A
git commit -q --no-verify -m "chore: scaffold initial tickets"

# ── Branch: feature/auth ──────────────────────────────────────────────────────
echo "==> Building feature/auth commit history"
g checkout -q -b feature/auth

# Commit 1
cat >> "$DEMO/work/task-1.task.md" <<'EOF'

## Plan

Break authentication into three layers:
- Transport: HTTPS only, HSTS headers
- Session: stateless JWT, 1-hour expiry, refresh tokens
- Identity: email + password for v1, OAuth2 in v2
EOF
git -C "$DEMO" add work/task-1.task.md
git -C "$DEMO" commit -q --no-verify -m "task-1: scaffold auth module"

# Commit 2 (unrelated — will be collapsed in the graph)
cat > "$DEMO/README.md" <<'EOF'
# myapp

A web application built with ticketry-managed tickets.
EOF
git -C "$DEMO" add README.md
git -C "$DEMO" commit -q --no-verify -m "docs: add README placeholder"

# Commit 3
cat >> "$DEMO/work/task-1.task.md" <<'EOF'

## Acceptance Criteria

- [ ] Passwords hashed with argon2id (min work factor 19)
- [ ] JWT signed with RS256, verified on every request
- [ ] Refresh tokens stored server-side with 7-day TTL
- [ ] Rate-limit login endpoint: 5 attempts per minute per IP
EOF
git -C "$DEMO" add work/task-1.task.md
git -C "$DEMO" commit -q --no-verify -m "task-1: add password hashing and JWT spec"

# Commit 4 (another unrelated)
mkdir -p "$DEMO/src"
cat > "$DEMO/src/main.rs" <<'EOF'
fn main() {
    println!("hello, world");
}
EOF
git -C "$DEMO" add src/main.rs
git -C "$DEMO" commit -q --no-verify -m "chore: add main entrypoint stub"

# Commit 5
cat >> "$DEMO/work/task-1.task.md" <<'EOF'

## Notes

Middleware order matters: rate limiter → JWT verify → route handler.
Keep auth logic out of route handlers — use an extractor pattern.
EOF
git -C "$DEMO" add work/task-1.task.md
git -C "$DEMO" commit -q --no-verify -m "task-1: wire up JWT middleware and route extractors"

# ── Merge feature/auth back to master ────────────────────────────────────────
echo "==> Merging feature/auth into master"
g checkout -q master
g merge -q --no-ff feature/auth -m "Merge branch 'feature/auth' into master"

# One more unrelated commit on master after the merge
echo "# Ticketry Demo" > "$DEMO/NOTICE"
git -C "$DEMO" add NOTICE
git -C "$DEMO" commit -q --no-verify -m "chore: add NOTICE file"

# ── Branch: feature/profile (unmerged) ───────────────────────────────────────
echo "==> Building feature/profile commit history (unmerged)"
g checkout -q -b feature/profile

cat >> "$DEMO/work/task-3.task.md" <<'EOF'

## Plan

Wire profile page to the auth system from task-1.
Show avatar, display name, and recent activity.
EOF
git -C "$DEMO" add work/task-3.task.md
git -C "$DEMO" commit -q --no-verify -m "task-3 task-1: scaffold profile page with auth integration"

cat >> "$DEMO/work/task-3.task.md" <<'EOF'

## Acceptance Criteria

- [ ] Avatar upload (JPEG/PNG, max 2 MB, resized to 256×256)
- [ ] Display name editable (max 64 chars)
- [ ] Activity feed shows last 10 completed tickets
EOF
git -C "$DEMO" add work/task-3.task.md
git -C "$DEMO" commit -q --no-verify -m "task-3: add avatar upload and activity feed spec"

# ── Go back to master for the thread demo setup ───────────────────────────────
g checkout -q master

# ── Thread demo: task-2 ───────────────────────────────────────────────────────
echo "==> Building thread conversation on task-2"

TICKET_FILE="work/task-2.task.md"

# Helper: commit the ticket file as a specific agent
thread_commit() {
  local name="$1" email="$2" msg="$3"
  (
    export GIT_AUTHOR_NAME="$name"
    export GIT_AUTHOR_EMAIL="$email"
    export GIT_COMMITTER_NAME="$name"
    export GIT_COMMITTER_EMAIL="$email"
    cd "$DEMO"
    git add "$TICKET_FILE"
    git commit -q --no-verify -m "$msg"
  )
}

# Opus (PM) opens the design discussion
cat >> "$DEMO/$TICKET_FILE" <<'EOF'

**Opus (PM):** We need a `Mailer` trait so we can swap providers without touching
callsites. Start with SendGrid (we already have an account and credits).
Key constraints: must not block request threads, retries on transient failures,
and full delivery logging for compliance. Target: shipped by end of sprint 4.
EOF
thread_commit "Opus (PM)" "opus@loumtechnologies.com" "task-2: thread reply"

# Sonnet (Dev) raises the queue question
cat >> "$DEMO/$TICKET_FILE" <<'EOF'

**Sonnet (Dev):** Agreed on the trait boundary. One design decision: should we
send inline (blocking the caller until SendGrid ACKs) or queue messages and
deliver async? At our current volume inline is fine, but with the profile page
coming (task-3) we could see spikes. I'd rather start async and get the
interface right now than retrofit it later.
EOF
thread_commit "Sonnet (Dev)" "sonnet@loumtechnologies.com" "task-2: thread reply"

# Opus replies
cat >> "$DEMO/$TICKET_FILE" <<'EOF'

**Opus (PM):** Good catch. Let's go async from day one — use an in-process
channel-based queue for v1 so we don't need a broker dependency yet. The
`Mailer::send` signature takes `async fn` and returns immediately; delivery
happens in a background task. We can slot in a real job queue in sprint 6
without touching callers.
EOF
thread_commit "Opus (PM)" "opus@loumtechnologies.com" "task-2: thread reply"

# Nate (human) closes out
cat >> "$DEMO/$TICKET_FILE" <<'EOF'

**Nate:** Confirmed. v1 scope: SendGrid provider + async `Mailer` trait +
in-process queue. @Sonnet take this in sprint 4, target done by Friday.
EOF
thread_commit "Nate" "nate@loumtechnologies.com" "task-2: thread reply"

# ── Final index ───────────────────────────────────────────────────────────────
echo "==> Indexing all branches"
t index >/dev/null 2>&1 || true

echo ""
echo "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━"
echo "  Demo repo ready at: $DEMO"
echo ""
echo "  Record commits view:"
echo "    cd $DEMO"
echo "    ticketry commits task-1"
echo ""
echo "  Record thread view:"
echo "    cd $DEMO"
echo "    ticketry thread task-2 show"
echo "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━"
