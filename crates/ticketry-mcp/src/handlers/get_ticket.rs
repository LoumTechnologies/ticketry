use anyhow::Result;
use serde_json::{json, Value};

use crate::args::TicketIdArgs;
use crate::rpc::Server;
use crate::tools::cycle_warning;

pub(crate) fn handle_get_ticket(server: &Server, args: &Value, branch: &str) -> Result<Value> {
    let args = TicketIdArgs::from_value(args)?;
    let query = &args.id;

    let t = match server.db.get_ticket(query, branch) {
        Ok(t) => t,
        Err(ticketry_core::Error::NotFound(_)) => {
            let slug_matches = server.db.get_tickets_by_slug(query, branch)?;
            match slug_matches.len() {
                0 => {
                    let states = server.db.get_ticket_branch_states(query)?;
                    if states.is_empty() {
                        anyhow::bail!("Ticket {query} not found");
                    }
                    return Ok(json!({
                        "id": query,
                        "present_on_current_branch": false,
                        "branch_states": states.iter().map(|(b, s)| json!({"branch": b, "status": s})).collect::<Vec<_>>(),
                        "_info": format!("Ticket {query} does not exist on branch '{branch}' but is present on other branches")
                    }));
                }
                1 => slug_matches.into_iter().next().ok_or_else(|| {
                    anyhow::anyhow!("internal error: expected exactly one slug match for '{query}'")
                })?,
                n => {
                    return Ok(json!({
                        "query": query,
                        "ambiguous": true,
                        "matches": slug_matches.iter().map(|t| json!({
                            "id": t.id,
                            "slug": t.slug,
                            "title": t.title,
                            "status": t.status
                        })).collect::<Vec<_>>(),
                        "_info": format!("{n} tickets share slug '{query}'. Use the full UUID to disambiguate.")
                    }));
                }
            }
        }
        Err(e) => return Err(e.into()),
    };
    let cycle_ids = server.db.find_cycle_ids_and_affected(branch)?;
    let warning = cycle_warning(&t.id, &cycle_ids);
    let states = server.db.get_ticket_branch_states(query)?;
    let mut val = serde_json::to_value(&t)?;
    val["full_path"] = json!(ticketry_core::absolute(&t.path));
    val["path"] = json!(ticketry_core::relative(&server.repo_root, &t.path));
    if states.len() > 1 {
        val["branch_states"] = json!(states
            .iter()
            .map(|(b, s)| json!({"branch": b, "status": s}))
            .collect::<Vec<_>>());
    }
    if let Some(w) = warning {
        val["_warning"] = json!(w);
    }
    Ok(val)
}
