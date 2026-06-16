use anyhow::Result;
use serde_json::{json, Value};

use crate::args::TicketIdArgs;
use crate::handlers::get_or_import;
use crate::rpc::Server;

pub(crate) fn handle_get_status(server: &Server, args: &Value, branch: &str) -> Result<Value> {
    let args = TicketIdArgs::from_value(args)?;
    let ticket = get_or_import(&server.db, &server.repo_root, &args.id, branch)?;
    Ok(json!({ "id": ticket.id, "slug": ticket.slug, "status": ticket.status }))
}
