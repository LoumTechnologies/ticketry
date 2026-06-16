# Worker E — Auto-derive parent/milestone done state (tasks 71-74)

## Summary

Implemented auto-derive of parent and milestone state when child tickets are set to "done".

## Changes

### crates/ticketry-core/src/db.rs
- Added `auto_derive_parent_and_milestone(branch, ticket_id)` — public entry point, returns `(Vec<parent_ids>, Vec<milestone_ids>)`
- Added `auto_close_parent(branch, ticket_id)` — checks if all siblings are done, auto-closes parent, recurses upward
- Added `auto_close_milestones(branch, ticket_id)` — checks each milestone the ticket belongs to, auto-closes if all done
- Fixed lifetime error in `resolve_milestone_slug` (used `find_map` instead of `filter_map().next()`)

### crates/ticketry-cli/src/commands/status.rs
- After setting status to "done", calls `db.auto_derive_parent_and_milestone()`
- Prints auto-close messages: "↳ Parent [task-78](work/task-78.task.md) auto-closed (all 2 children done)"

### crates/ticketry-cli/src/commands/move_.rs
- Same auto-derive call in the deprecated `move` path

### crates/ticketry-mcp/src/main.rs
- Auto-derive added to `set_status` handler: returns `auto_closed: { parents: [...], milestones: [...] }`
- Auto-derive added to `promote_ticket` handler
- `demote_ticket` does NOT trigger auto-derive (only "done" triggers propagation)

## Validation

- Unit tests: 5/5 pass (`cargo test -p ticketry-core`)
- Full build: passes (`cargo build`)
- Parent auto-close: created parent ([task-78](work/task-78.task.md)) + 2 children, marked both done → parent auto-closed ✅
- Milestone auto-close: created milestone ([milestone-15](work/milestone-15.task.md)) + 2 tickets, marked both done → milestone auto-closed ✅
- Manual override: set parent back to "todo" after auto-close → stays "todo" ✅
- Grandparent propagation: verified via recursion in `auto_close_parent`

## Risks

- `--milestone` flag doesn't resolve slug→UUID (pre-existing issue from [milestone-10](work/milestone-10.task.md))
- No test coverage for auto-derive functions in test suite (integration test needed)
