use anyhow::Result;
use serde_json::{json, Value};
use ticketry_core::TicketFilter;

use crate::args::ListTicketsArgs;
use crate::rpc::Server;
use crate::tools::{resolve_milestone_optional, ticket_summary};

pub(crate) fn handle_list_tickets(server: &Server, args: &Value, branch: &str) -> Result<Value> {
    let args = ListTicketsArgs::from_value(args)?;
    let milestone_id = resolve_milestone_optional(&server.db, branch, args.milestone.as_deref())?;
    let cycle_ids = server.db.find_cycle_ids_and_affected(branch)?;
    let divergent_ids = server.db.find_divergent_ticket_ids()?;

    match args.mode.as_str() {
        "next" => {
            let mut tickets =
                server
                    .db
                    .query_unblocked(milestone_id.as_deref(), &[], None, &server.config)?;
            ticketry_core::git::retain_live_branch_tickets(
                &mut tickets,
                &server.repo_root,
                branch,
            );
            Ok(json!({
                "tickets": tickets.iter().map(|t| ticket_summary(&server.repo_root, t, &cycle_ids, &divergent_ids)).collect::<Vec<_>>()
            }))
        }
        "blocked" => {
            let mut tickets =
                server
                    .db
                    .query_blocked(milestone_id.as_deref(), &[], None, &server.config)?;
            ticketry_core::git::retain_live_branch_tickets(
                &mut tickets,
                &server.repo_root,
                branch,
            );
            Ok(json!({
                "tickets": tickets.iter().map(|t| ticket_summary(&server.repo_root, t, &cycle_ids, &divergent_ids)).collect::<Vec<_>>()
            }))
        }
        _ => {
            let filter = TicketFilter {
                status: args.status,
                assignee: args.assignee,
                milestone_id,
                label: args.label,
                search_query: args.query,
                is_milestone: Some(false),
                ..Default::default()
            };
            let mut tickets = server.db.query_tickets(&filter)?;
            ticketry_core::git::retain_live_branch_tickets(
                &mut tickets,
                &server.repo_root,
                branch,
            );
            let mut ghost_tickets = server.db.get_tickets_not_on_branch(branch)?;
            ticketry_core::git::retain_live_branch_tickets(
                &mut ghost_tickets,
                &server.repo_root,
                branch,
            );
            Ok(json!({
                "tickets": tickets.iter().map(|t| ticket_summary(&server.repo_root, t, &cycle_ids, &divergent_ids)).collect::<Vec<_>>(),
                "tickets_on_other_branches": ghost_tickets.iter().map(|t| {
                    let mut s = ticket_summary(&server.repo_root, t, &cycle_ids, &divergent_ids);
                    s["source_branch"] = json!(t.branch);
                    s
                }).collect::<Vec<_>>()
            }))
        }
    }
}
