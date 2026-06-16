use anyhow::Result;
use serde_json::{json, Value};
use ticketry_core::TicketFilter;

use crate::args::EmptyArgs;
use crate::rpc::Server;
use crate::tools::ticket_summary;

pub(crate) fn handle_list_milestones(server: &Server, args: &Value, branch: &str) -> Result<Value> {
    let _args = EmptyArgs::from_value(args)?;
    let milestones = server.db.query_tickets(&TicketFilter {
        branch: Some(branch.to_string()),
        is_milestone: Some(true),
        ..Default::default()
    })?;
    let cycle_ids = server.db.find_cycle_ids_and_affected(branch)?;
    let divergent_ids = server.db.find_divergent_ticket_ids()?;
    Ok(json!({
        "milestones": milestones.iter().map(|t| ticket_summary(&server.repo_root, t, &cycle_ids, &divergent_ids)).collect::<Vec<_>>()
    }))
}
