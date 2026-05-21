# Spec: Branch-Aware Ticket State

## Overview

Git branches are a first-class concept in ticketry. The same ticket ID can exist
with different statuses, descriptions, or fields across branches. All interfaces
MUST surface cross-branch divergence rather than silently returning only the
current-branch view.

---

## Definitions

- **Home branch**: the git branch that is currently checked out (the caller's
  active context).
- **Divergent ticket**: a ticket whose `status` differs on at least one other
  branch compared to the home branch.
- **Branch snapshot**: a `{ branch, status }` record capturing a ticket's state
  on one specific branch.

---

## Requirements

### R-BRANCH-1 — `get_ticket` MUST include all branch snapshots

GIVEN a ticket with ID `T` is requested via the `get_ticket` MCP tool,  
WHEN `T` exists on the home branch,  
THEN the response MUST include a `branch_states` array containing one entry per
branch where `T` is indexed, each with at least `branch` and `status` fields.

The entry for the home branch MUST be present in `branch_states`.  
The order of entries is unspecified.

**Example response fragment:**
```json
{
  "id": "task-3",
  "status": "in-progress",
  "branch_states": [
    { "branch": "main",           "status": "done"        },
    { "branch": "feature-login",  "status": "in-progress" }
  ]
}
```

### R-BRANCH-2 — `list_tickets` MUST flag divergent tickets

GIVEN tickets are listed via the `list_tickets` MCP tool (with default or explicit
`all_branches=false`),  
WHEN a ticket in the result set has a different `status` on any other indexed branch,  
THEN that ticket's summary MUST include a `branch_states` array (same shape as
R-BRANCH-1) so the caller can see the divergence without a follow-up call.

Tickets whose status is identical across all branches where they exist MAY omit
`branch_states` or include it as an empty array.

### R-BRANCH-3 — `get_ticket` on missing home-branch ticket MUST still return branch snapshots

GIVEN a ticket ID `T` does NOT exist on the home branch,  
WHEN `get_ticket` is called with that ID,  
THEN instead of returning a "not found" error, the response MUST return the
available branch snapshots under `branch_states` and set a top-level
`not_on_current_branch: true` flag, so the caller understands the ticket exists
elsewhere.

### R-BRANCH-4 — TUI detail pane MUST show branch states for divergent tickets

GIVEN the TUI is open and a ticket is selected,  
WHEN that ticket has a different status on at least one other branch,  
THEN the detail pane MUST display a "Branch states" section listing each branch
and its status.  
Branches where the ticket does not exist MUST NOT appear in this section.

### R-BRANCH-5 — TUI list MUST mark divergent tickets

GIVEN the TUI ticket list is rendered,  
WHEN a listed ticket has a different status on at least one other indexed branch,  
THEN a visible indicator (e.g. `≠`) MUST appear next to that ticket's row.

### R-BRANCH-6 — Tickets absent from the current branch MUST still be visible

GIVEN a ticket ID `T` is indexed on one or more branches but does NOT exist on
the home branch,  
WHEN tickets are listed via `list_tickets` (default or `all_branches=false`),  
THEN `T` MUST appear in the results with its most-recently-indexed state (status,
title, etc.) taken from any branch that has it, and MUST carry
`not_on_current_branch: true` plus a `branch_states` array so the caller knows
where the ticket does exist.

WHEN the TUI renders its ticket list,  
THEN such tickets MUST appear in the list, visually distinguished (e.g. dimmed or
prefixed with `~`) to indicate they are not present on the current branch.

Rationale: omitting these tickets would make cross-branch work invisible and
defeat the purpose of the shared index.

### R-BRANCH-7 — Branch state queries MUST reflect the current index

Branch snapshots returned by any interface MUST be derived from the live SQLite
index at the time of the request. They MUST NOT be cached between requests or
computed from stale data.

Branch snapshots returned by any interface MUST be derived from the live SQLite
index at the time of the request. They MUST NOT be cached between requests or
computed from stale data.

See [[indexing]] for guarantees about what the index contains per branch.
