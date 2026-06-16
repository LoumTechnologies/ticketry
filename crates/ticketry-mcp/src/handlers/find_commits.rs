use anyhow::Result;
use serde_json::{json, Value};

use crate::args::FindTicketCommitsArgs;
use crate::handlers::resolve_ticket_strict;
use crate::rpc::Server;

pub(crate) fn handle_find_ticket_commits(
    server: &Server,
    args: &Value,
    branch: &str,
) -> Result<Value> {
    let args = FindTicketCommitsArgs::from_value(args)?;

    let mut tickets = Vec::new();
    let mut all_descendant_ids: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    for query in &args.ids {
        let ticket = resolve_ticket_strict(&server.db, branch, query)?;
        let descendants = server.db.get_descendant_ids(&ticket.id, branch)?;
        all_descendant_ids.extend(descendants);
        tickets.push(ticket);
    }

    let ticket_ids: Vec<&str> = tickets.iter().map(|t| t.id.as_str()).collect();
    let commits = ticketry_core::find_ticket_commits(
        &server.db,
        &server.repo_root,
        &ticket_ids,
        branch,
        args.max_count,
    )?;

    Ok(json!({
        "tickets": tickets.iter().map(|t| json!({
            "id": t.id,
            "slug": t.slug,
            "title": t.title
        })).collect::<Vec<_>>(),
        "descendant_count": all_descendant_ids.len(),
        "commits": commits.iter().map(|c| json!({
            "hash": c.hash,
            "short_hash": c.short_hash,
            "author": c.author,
            "date": c.date,
            "refs": c.refs,
            "subject": c.subject,
            "matched_term": c.matched_term
        })).collect::<Vec<_>>()
    }))
}
