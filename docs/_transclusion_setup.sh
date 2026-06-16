#!/usr/bin/env bash
# Transclusion demo setup — see docs/transclusion.md
#
# Extends the shared commits/thread demo with @-include examples for tickets,
# CLAUDE.md, and SKILL.md.
set -euo pipefail

DEMO=$(bash "$(dirname "$0")/_setup.sh" 2>/dev/null)

log() { echo "==> $*" >&2; }
g()   { git -C "$DEMO" "$@"; }
gc()  { g commit -q --no-verify "$@"; }

log "Adding transclusion demo files"

mkdir -p "$DEMO/docs/shared"
cat > "$DEMO/docs/shared/acceptance-template.md" <<'EOF'
## Acceptance Criteria

- [ ] Feature works end-to-end
- [ ] Tests cover the happy path
EOF

cat >> "$DEMO/work/task-2.task.md" <<'EOF'

@docs/shared/acceptance-template.md
EOF

cat > "$DEMO/CLAUDE.md" <<'EOF'
@AGENTS.md

## Active work

Pin the ticket you are implementing so context stays in sync with the backlog:

@work/task-1.task.md
EOF

mkdir -p "$DEMO/.cursor/skills/active-work"
cat > "$DEMO/.cursor/skills/active-work/SKILL.md" <<'EOF'
# Active work skill

Load the current ticket body into agent context:

@work/task-2.task.md
EOF

g add docs/shared/acceptance-template.md work/task-2.task.md CLAUDE.md .cursor/skills/active-work/SKILL.md
gc -m "task-46: add transclusion demo files"

log "Resolving bare ticket references"
(cd "$DEMO" && ticketry fix) >/dev/null 2>&1 || true

log "Creating ticket with transcluded task body"
# Create after `ticketry fix` so the @work/task-1.task.md path is not rewritten.
(cd "$DEMO" && ticketry new "Auth context wrapper") >/dev/null
TASK4="$DEMO/work/task-4.task.md"
python3 - <<'PY' "$TASK4"
import sys
path = sys.argv[1]
with open(path) as f:
    content = f.read()
marker = "---\n\n"
idx = content.index(marker) + len(marker)
with open(path, "w") as f:
    f.write(content[:idx] + "@work/task-1.task.md\n")
PY
g add work/task-4.task.md
gc -m "task-46: ticket body transcludes task-1"

log "Indexing"
(cd "$DEMO" && ticketry index) >/dev/null 2>&1 || true

echo "$DEMO"