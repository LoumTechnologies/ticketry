use anyhow::Result;
use serde_json::{json, Value};

use crate::args::{ThreadShowArgs, TicketIdArgs};
use crate::handlers::get_or_import;
use crate::rpc::Server;

pub(crate) fn handle_thread_show(server: &Server, args: &Value, branch: &str) -> Result<Value> {
    let args = ThreadShowArgs::from_value(args)?;
    let ticket = get_or_import(&server.db, &server.repo_root, &args.id, branch)?;
    let file_path = ticketry_core::relative_utf8(&server.repo_root, &ticket.path)
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    let agent = if let Some(ref raw) = args.agent {
        ticketry_core::resolve_agent_identity(Some(raw))?
    } else {
        ticketry_core::resolve_agent_identity(None)?
    };
    let caller = agent.0;

    let spans = ticketry_core::word_level_blame(&server.repo_root, file_path)?;
    let lines = ticketry_core::build_thread_lines(&ticket.description, &spans, &caller);
    let utterances = ticketry_core::build_thread_view(&ticket.description, &spans, &caller);
    let is_assignee = ticketry_core::caller_is_assignee(&caller, ticket.assignee.as_deref());
    let authors = ticketry_core::list_thread_authors(&server.repo_root, file_path)?;
    let full_path = ticketry_core::absolute(&ticket.path);
    let path = ticketry_core::relative(&server.repo_root, &ticket.path);

    Ok(json!({
        "ticket_id": ticket.id,
        "ticket_slug": ticket.slug,
        "ticket_title": ticket.title,
        "path": path,
        "full_path": full_path,
        "file_path": full_path,
        "assignee": ticket.assignee,
        "caller": caller,
        "caller_is_assignee": is_assignee,
        "authors": authors,
        "lines": lines.iter().map(|l| json!({
            "text": l.text,
            "author": l.author,
            "commit_hash": l.commit_hash,
            "timestamp": l.timestamp,
            "is_caller": l.is_caller,
            "needs_response": is_assignee && l.needs_response,
            "is_first": l.is_first,
            "annotations": l.annotations.iter().map(|a| json!({
                "start_col": a.start_col,
                "end_col": a.end_col,
                "author": a.author,
                "is_caller": a.is_caller
            })).collect::<Vec<_>>()
        })).collect::<Vec<_>>(),
        "utterances": utterances.iter().map(|u| json!({
            "author": u.author,
            "is_caller": u.is_caller,
            "needs_response": is_assignee && u.needs_response,
            "text": u.text,
            "commit_hash": u.commit_hash,
            "timestamp": u.timestamp
        })).collect::<Vec<_>>()
    }))
}

pub(crate) fn handle_thread_history(server: &Server, args: &Value, branch: &str) -> Result<Value> {
    let args = TicketIdArgs::from_value(args)?;
    let ticket = get_or_import(&server.db, &server.repo_root, &args.id, branch)?;
    let file_path = ticketry_core::relative_utf8(&server.repo_root, &ticket.path)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let snapshots = ticketry_core::thread_history(&server.repo_root, file_path)?;

    Ok(json!({
        "ticket_id": ticket.id,
        "ticket_slug": ticket.slug,
        "ticket_title": ticket.title,
        "snapshots": snapshots.iter().map(|s| {
            let kind = if s.is_refactor { "refactor" } else { "reply" };
            json!({
                "commit_hash": s.commit_hash,
                "author": s.author,
                "date": s.date,
                "subject": s.subject,
                "kind": kind,
                "body": s.body
            })
        }).collect::<Vec<_>>()
    }))
}
