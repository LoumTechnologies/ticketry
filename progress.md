# Progress

## Status
Complete — auto-derive parent/milestone done state (tasks 71-74)

## Tasks Completed
- [task-71](work/task-71.task.md): Auto-derive hook to set_status code path (CLI and MCP) ✅
- [task-72](work/task-72.task.md): Auto-close parent ticket when all children are done ✅
- [task-73](work/task-73.task.md): Auto-close milestone when all its tickets are done ✅
- [task-74](work/task-74.task.md): Allow manual override: setting status directly bypasses auto-derive ✅

## Files Changed
- crates/ticketry-core/src/db.rs — added auto_derive_parent_and_milestone, auto_close_parent, auto_close_milestones
- crates/ticketry-cli/src/commands/status.rs — call auto-derive after "done" status set
- crates/ticketry-cli/src/commands/move_.rs — same for deprecated move path
- crates/ticketry-mcp/src/main.rs — call auto-derive in set_status and promote_ticket

## Notes
- Auto-derive only triggers when status is changed to "done"
- Parent propagation recurses upward (grandparent also auto-closes if its children are all done)
- Milestones check all tickets in the milestone; archived tickets count as "done"
- Manual override always wins — setting a parent/milestone back to non-done bypasses auto-derive
- Tested with real tickets: parent auto-close ([task-78](work/task-78.task.md)), milestone auto-close ([milestone-15](work/milestone-15.task.md))
- `--milestone` flag in `ticketry new` does not resolve milestone slug to UUID — need follow-up fix
