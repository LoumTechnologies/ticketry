use anyhow::Result;
use serde_json::{json, Value};
use ticketry_core::TicketFilter;

use crate::args::BoardArgs;
use crate::rpc::Server;
use crate::tools::ticket_summary;

pub(crate) fn handle_board(server: &Server, args: &Value, branch: &str) -> Result<Value> {
    let args = BoardArgs::from_value(args)?;
    let filter = TicketFilter {
        branch: Some(branch.to_string()),
        milestone_id: args.milestone,
        is_milestone: Some(false),
        ..Default::default()
    };
    let all = server.db.query_tickets(&filter)?;
    let cycle_ids = server.db.find_cycle_ids_and_affected(branch)?;
    let divergent_ids = server.db.find_divergent_ticket_ids()?;
    let mut columns: serde_json::Map<String, Value> = serde_json::Map::new();
    for status in &server.config.statuses.list {
        if status == "archived" && !args.include_archived {
            continue;
        }
        let col: Vec<_> = all
            .iter()
            .filter(|t| &t.status == status)
            .map(|t| ticket_summary(&server.repo_root, t, &cycle_ids, &divergent_ids))
            .collect();
        columns.insert(status.clone(), json!(col));
    }
    Ok(json!({"columns": columns}))
}
