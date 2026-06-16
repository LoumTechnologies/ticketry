use std::path::Path;

use anyhow::Result;
use serde_json::{json, Value};
use ticketry_core::Config;

pub(crate) fn ticket_summary(
    repo_root: &Path,
    t: &ticketry_core::Ticket,
    cycle_ids: &std::collections::HashSet<String>,
    divergent_ids: &std::collections::HashSet<String>,
) -> Value {
    let mut v = json!({
        "id": t.id,
        "slug": t.slug,
        "title": t.title,
        "status": t.status,
        "is_milestone": t.is_milestone,
        "parent_id": t.parent_id,
        "assignee": t.assignee,
        "priority": t.priority.as_ref().map(|p| p.to_string()),
        "labels": t.labels,
        "milestones": t.milestones,
        "relations": t.relations,
        "depends_on": t.depends_on,
        "path": ticketry_core::relative(repo_root, &t.path),
        "full_path": ticketry_core::absolute(&t.path),
    });
    if divergent_ids.contains(&t.id) {
        v["divergent"] = json!(true);
    }
    if let Some(w) = cycle_warning(&t.id, cycle_ids) {
        v["_warning"] = json!(w);
    }
    v
}

pub(crate) fn cycle_warning(
    id: &str,
    cycle_ids: &std::collections::HashSet<String>,
) -> Option<String> {
    if cycle_ids.contains(id) {
        Some(format!(
            "Circular dependency detected: ticket {id} or one of its ancestors is part of a dependency cycle"
        ))
    } else {
        None
    }
}

/// Build a warning string if the ticket body is shorter than the configured minimum.
pub(crate) fn min_body_warning(config: &Config, body: &str, slug: &str) -> Option<String> {
    let min = config.ticket.min_body?;
    let trimmed = body.trim();
    if trimmed.len() < min {
        Some(format!(
            "Ticket '{}' body is {} chars (minimum is {}). \
             Consider adding acceptance criteria or a `See parent:` reference.",
            slug,
            trimmed.len(),
            min
        ))
    } else {
        None
    }
}

/// Resolve a milestone value that may be a UUID or a slug.
/// Returns the milestone UUID if found, or the raw value if it looks like a UUID,
/// or None if not provided.
pub(crate) fn resolve_milestone_optional(
    db: &ticketry_core::Database,
    branch: &str,
    raw: Option<&str>,
) -> Result<Option<String>> {
    let raw = match raw {
        Some(s) if !s.is_empty() => s,
        _ => return Ok(None),
    };
    // Try direct UUID lookup first
    match db.get_ticket(raw, branch) {
        Ok(t) if t.is_milestone => return Ok(Some(t.id)),
        _ => {}
    }
    // Try slug resolution
    if let Some(uuid) = db.resolve_milestone_slug(branch, raw)? {
        return Ok(Some(uuid));
    }
    // Pass through as-is (might be a UUID not in DB yet)
    Ok(Some(raw.to_string()))
}

pub(crate) fn tools_manifest() -> Value {
    json!([
        {
            "name": "list_tickets",
            "description": "List tickets. Use mode='next' for unblocked, mode='blocked' for blocked, or pass a query for text search. Each ticket includes path (repo-relative) and full_path (absolute filesystem path).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "status": { "type": "string" },
                    "assignee": { "type": "string" },
                    "milestone": { "type": "string" },
                    "label": { "type": "string" },
                    "query": { "type": "string", "description": "Search query matched against title and description" },
                    "mode": { "type": "string", "description": "List mode: 'all' (default), 'next' (unblocked), or 'blocked'" }
                }
            }
        },
        {
            "name": "get_ticket",
            "description": "Get a single ticket by ID. Response includes path (repo-relative) and full_path (absolute filesystem path).",
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": { "id": { "type": "string" } }
            }
        },
        {
            "name": "create_ticket",
            "description": "Create a new ticket.",
            "inputSchema": {
                "type": "object",
                "required": ["title"],
                "properties": {
                    "title": { "type": "string" },
                    "status": { "type": "string" },
                    "parent": { "type": "string" },
                    "milestones": { "type": "array", "items": { "type": "string" } },
                    "depends_on": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "IDs of tickets that must be completed before this one"
                    },
                    "path": {
                        "type": "string",
                        "description": "Optional file path (absolute or relative to repo root) where the ticket should be created"
                    },
                    "ticket_type": {
                        "type": "string",
                        "description": "Optional ticket type (must match a configured [[ticket_types]]). If omitted, uses default_type from config."
                    }
                }
            }
        },
        {
            "name": "set_status",
            "description": "Change the status of a ticket (edits frontmatter in-place, never moves the file).",
            "inputSchema": {
                "type": "object",
                "required": ["id", "status"],
                "properties": {
                    "id": { "type": "string" },
                    "status": { "type": "string" }
                }
            }
        },
        {
            "name": "get_status",
            "description": "Get the current status of a ticket.",
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": {
                    "id": { "type": "string" }
                }
            }
        },
        {
            "name": "delete_ticket",
            "description": "Delete a ticket.",
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": { "id": { "type": "string" } }
            }
        },
        {
            "name": "list_milestones",
            "description": "List all milestones.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "create_milestone",
            "description": "Create a new milestone.",
            "inputSchema": {
                "type": "object",
                "required": ["title"],
                "properties": {
                    "title": { "type": "string" },
                    "status": { "type": "string" }
                }
            }
        },
        {
            "name": "index",
            "description": "Re-index all branches into the database.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "board",
            "description": "Show kanban board grouped by status. Each ticket includes path (repo-relative) and full_path (absolute filesystem path).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "milestone": { "type": "string", "description": "Filter by milestone (slug or UUID)" },
                    "include_archived": { "type": "boolean", "description": "Include archived tickets" }
                }
            }
        },
        {
            "name": "find_ticket_commits",
            "description": "Find git commits related to tickets by searching commit messages for their slugs/UUIDs (case-insensitive). Also searches for child tickets recursively.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "ids": { "type": "array", "items": { "type": "string" }, "description": "Ticket IDs (UUIDs or slugs) — one or more" },
                    "id": { "type": "string", "description": "Single ticket ID (UUID or slug) — deprecated alias for ids" },
                    "max_count": { "type": "number", "description": "Maximum number of commits to return" }
                }
            }
        },
        {
            "name": "thread_show",
            "description": "Show the conversation thread for a ticket with word-level git-blame attribution. No signatures or formatting voices — git blame IS the attribution layer. Use agent parameter to set perspective (utterances from the calling agent are marked as [you]). Agent identity falls back to GIT_AUTHOR_NAME env var or git config. Response includes path (repo-relative), full_path (absolute), and file_path (legacy alias for full_path).",
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": {
                    "id": { "type": "string", "description": "Ticket ID (UUID or slug)" },
                    "agent": { "type": "string", "description": "Agent identity for perspective view, e.g. 'Opus (PM)'. Falls back to GIT_AUTHOR_NAME env var or git config." }
                }
            }
        },
        {
            "name": "thread_history",
            "description": "View the full thread history of a ticket — all commits that touched the file, including versions before refactoring. Includes body content at each commit.",
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": {
                    "id": { "type": "string", "description": "Ticket ID (UUID or slug)" }
                }
            }
        }
    ])
}
