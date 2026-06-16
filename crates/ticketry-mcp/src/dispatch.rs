use anyhow::Result;
use serde_json::Value;

use crate::handlers::{
    handle_board, handle_create_milestone, handle_create_ticket, handle_delete_ticket,
    handle_find_ticket_commits, handle_get_status, handle_get_ticket, handle_index,
    handle_list_milestones, handle_list_tickets, handle_set_status, handle_thread_history,
    handle_thread_show,
};
use crate::rpc::Server;

pub(crate) fn call_tool(server: &Server, name: &str, args: &Value) -> Result<Value> {
    let branch = server.branch();

    // Reindex before every call. Capture the error instead of silently discarding it:
    // a failed reindex means the DB may be stale or was left empty by a prior partial
    // reindex. The SAVEPOINT in db.reindex_branch ensures old data survives a failure.
    let reindex_err = ticketry_core::reindex_branch(&server.db, &server.repo_root, &branch)
        .err()
        .map(|e| {
            format!(
                "REINDEX FAILED ({e}). The DB index may be stale. \
             A write lock is likely held by another ticketry process (e.g. `ticketry ui`). \
             Close it, then run `ticketry index` to rebuild the index."
            )
        });

    let mut value = dispatch_tool(server, name, args, &branch)?;

    // ── Consistency and health checks ────────────────────────────────────
    let mut warnings: Vec<String> = Vec::new();

    // Reindex failure warning.
    if let Some(e) = reindex_err {
        warnings.push(e);
    }

    // Health checks.
    let health_issues = ticketry_core::health::run_checks(&server.db, &server.repo_root, &branch);
    for issue in &health_issues {
        let severity = match issue.severity {
            ticketry_core::health::Severity::Error => "ERROR",
            ticketry_core::health::Severity::Warning => "WARNING",
            ticketry_core::health::Severity::Info => "INFO",
        };
        let fixable = if issue.fixable {
            " (fixable with `ticketry fix`)"
        } else {
            ""
        };
        warnings.push(format!(
            "HEALTH_{severity} [{code}]: {title}{fixable} — {detail}",
            code = issue.code,
            title = issue.title,
            detail = issue.detail
        ));
    }

    // Orphaned milestone references.
    if let Ok(orphans) = server.db.find_orphaned_milestone_refs(&branch) {
        for (ticket_id, ms_id) in &orphans {
            warnings.push(format!(
                "CONSISTENCY ERROR: ticket '{ticket_id}' references milestone '{ms_id}' \
                 which does NOT exist in the DB on branch '{branch}'. \
                 The milestone may exist on another branch, or the index is stale \
                 (run `ticketry index`)."
            ));
        }
    }

    if !warnings.is_empty() {
        let prefixed: Vec<String> = warnings.iter().map(|w| format!("⚠ {w}")).collect();
        if let Some(obj) = value.as_object_mut() {
            obj.insert(
                "_CONSISTENCY_WARNINGS".to_string(),
                serde_json::json!(prefixed),
            );
        }
    }

    Ok(value)
}

pub(crate) fn dispatch_tool(
    server: &Server,
    name: &str,
    args: &Value,
    branch: &str,
) -> Result<Value> {
    match name {
        "list_tickets" => handle_list_tickets(server, args, branch),
        "get_ticket" => handle_get_ticket(server, args, branch),
        "create_ticket" => handle_create_ticket(server, args, branch),
        "move_ticket" | "set_status" => handle_set_status(server, args, branch),
        "delete_ticket" => handle_delete_ticket(server, args, branch),
        "list_milestones" => handle_list_milestones(server, args, branch),
        "create_milestone" => handle_create_milestone(server, args, branch),
        "get_status" => handle_get_status(server, args, branch),
        "index" => handle_index(server, args),
        "board" => handle_board(server, args, branch),
        "find_ticket_commits" => handle_find_ticket_commits(server, args, branch),
        "thread_show" => handle_thread_show(server, args, branch),
        "thread_history" => handle_thread_history(server, args, branch),
        other => anyhow::bail!("Unknown tool: {other}"),
    }
}

#[cfg(test)]
mod tests;
