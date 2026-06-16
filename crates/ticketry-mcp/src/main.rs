/// MCP server for ticketry — speaks JSON-RPC 2.0 over stdin/stdout.
///
/// Tools exposed:
///   list_tickets (mode=next|blocked), list_milestones, create_milestone,
///   index, board
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use ticketry_core::{
    git, parser,
    workflow::{run_automations_after_mutation, ticket_to_fields, AutomationEvent},
    Config, Database, TicketFilter,
};

// ── JSON-RPC types ───────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct Request {
    id: Option<Value>,
    method: String,
    params: Option<Value>,
}

#[derive(Serialize)]
struct Response {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<RpcError>,
}

#[derive(Serialize)]
struct RpcError {
    code: i32,
    message: String,
}

impl Response {
    fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        }
    }
    fn err(id: Value, code: i32, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(RpcError {
                code,
                message: message.into(),
            }),
        }
    }
}

// ── Server state ─────────────────────────────────────────────────────────────

struct Server {
    repo_root: std::path::PathBuf,
    config: Config,
    db: Database,
}

impl Server {
    fn open() -> Result<Self> {
        let cwd = std::env::current_dir()?;
        let repo_root = git::find_repo_root(&cwd)?;
        let config = Config::load(&repo_root)?;
        let db = Database::open(&repo_root.join(".ticketry").join("index.db"))?;
        Ok(Self {
            repo_root,
            config,
            db,
        })
    }

    fn branch(&self) -> String {
        git::current_branch(&self.repo_root).unwrap_or_else(|_| "HEAD".into())
    }
}

// ── Tool dispatch ─────────────────────────────────────────────────────────────

fn dispatch(server: &Server, method: &str, params: &Value) -> Result<Value> {
    match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "ticketry", "version": env!("CARGO_PKG_VERSION") }
        })),

        "tools/list" => Ok(json!({ "tools": tools_manifest() })),

        "tools/call" => {
            let name = params["name"].as_str().unwrap_or("");
            let args = &params["arguments"];
            match call_tool(server, name, args) {
                Ok(value) => Ok(json!({
                    "content": [{ "type": "text", "text": value.to_string() }]
                })),
                Err(e) => Ok(json!({
                    "content": [{ "type": "text", "text": e.to_string() }],
                    "isError": true
                })),
            }
        }

        _ => anyhow::bail!("Method not found: {method}"),
    }
}

fn call_tool(server: &Server, name: &str, args: &Value) -> Result<Value> {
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
            obj.insert("_CONSISTENCY_WARNINGS".to_string(), json!(prefixed));
        }
    }

    Ok(value)
}

/// Fetch a ticket by ID, importing it from another branch if absent from current branch.
fn get_or_import(
    db: &ticketry_core::Database,
    repo_root: &std::path::Path,
    id: &str,
    branch: &str,
) -> Result<ticketry_core::Ticket> {
    match db.get_ticket(id, branch) {
        Ok(t) => Ok(t),
        Err(ticketry_core::Error::NotFound(_)) => {
            let path = ticketry_core::import_ticket_from_branch(db, repo_root, id, branch)?;
            let ticket = parser::parse_ticket_file(&path, branch)?;
            db.upsert_ticket(&ticket)?;
            Ok(ticket)
        }
        Err(e) => Err(e.into()),
    }
}

fn dispatch_tool(server: &Server, name: &str, args: &Value, branch: &str) -> Result<Value> {
    match name {
        "list_tickets" => {
            let mode = args["mode"].as_str().unwrap_or("all");
            let query = args["query"].as_str().map(str::to_string);
            let milestone_id =
                resolve_milestone_optional(&server.db, branch, args["milestone"].as_str())?;
            let cycle_ids = server.db.find_cycle_ids_and_affected(branch)?;
            let divergent_ids = server.db.find_divergent_ticket_ids()?;

            match mode {
                "next" => {
                    let tickets = server.db.query_unblocked(
                        milestone_id.as_deref(),
                        &[],
                        None,
                        &server.config,
                    )?;
                    Ok(json!({
                        "tickets": tickets.iter().map(|t| ticket_summary(t, &cycle_ids, &divergent_ids)).collect::<Vec<_>>()
                    }))
                }
                "blocked" => {
                    let tickets = server.db.query_blocked(
                        milestone_id.as_deref(),
                        &[],
                        None,
                        &server.config,
                    )?;
                    Ok(json!({
                        "tickets": tickets.iter().map(|t| ticket_summary(t, &cycle_ids, &divergent_ids)).collect::<Vec<_>>()
                    }))
                }
                _ => {
                    let filter = TicketFilter {
                        status: args["status"].as_str().map(str::to_string),
                        assignee: args["assignee"].as_str().map(str::to_string),
                        milestone_id,
                        label: args["label"].as_str().map(str::to_string),
                        search_query: query,
                        is_milestone: Some(false),
                        ..Default::default()
                    };
                    let tickets = server.db.query_tickets(&filter)?;
                    let ghost_tickets = server.db.get_tickets_not_on_branch(branch)?;
                    Ok(json!({
                        "tickets": tickets.iter().map(|t| ticket_summary(t, &cycle_ids, &divergent_ids)).collect::<Vec<_>>(),
                        "tickets_on_other_branches": ghost_tickets.iter().map(|t| {
                            let mut s = ticket_summary(t, &cycle_ids, &divergent_ids);
                            s["source_branch"] = json!(t.branch);
                            s
                        }).collect::<Vec<_>>()
                    }))
                }
            }
        }

        "get_ticket" => {
            let query = args["id"].as_str().unwrap_or("");
            // Try UUID lookup first
            let t = match server.db.get_ticket(query, branch) {
                Ok(t) => Some(t),
                Err(ticketry_core::Error::NotFound(_)) => {
                    // Try slug lookup
                    let slug_matches = server.db.get_tickets_by_slug(query, branch)?;
                    match slug_matches.len() {
                        0 => {
                            // Not found by UUID or slug — try cross-branch states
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
                        1 => Some(slug_matches.into_iter().next().unwrap()),
                        n => {
                            // Ambiguous slug — return all matches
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
            let t = t.unwrap();
            let cycle_ids = server.db.find_cycle_ids_and_affected(branch)?;
            let warning = cycle_warning(&t.id, &cycle_ids);
            let states = server.db.get_ticket_branch_states(query)?;
            let mut val = serde_json::to_value(&t)?;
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

        "create_ticket" => {
            let title = args["title"].as_str().unwrap_or("Untitled");
            let status = args["status"]
                .as_str()
                .unwrap_or(&server.config.statuses.default)
                .to_string();
            let parent = args["parent"].as_str();
            let milestones: Vec<String> = args["milestones"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let depends_on: Vec<String> = args["depends_on"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let path_arg = args["path"].as_str();
            // task-96: extract optional ticket_type parameter
            let ticket_type = args["ticket_type"]
                .as_str()
                .map(str::to_string)
                .or_else(|| server.config.ticket.default_type.clone());

            let config = server.config.clone();

            // task-96: validate type and get its prefix
            let type_prefix = if let Some(ref tt) = ticket_type {
                let type_config = config
                    .ticket_types
                    .iter()
                    .find(|t| &t.name == tt)
                    .ok_or_else(|| {
                        let valid_types: Vec<&str> = config
                            .ticket_types
                            .iter()
                            .map(|t| t.name.as_str())
                            .collect();
                        anyhow::anyhow!(
                            "Invalid ticket type '{}'. Valid types: {}",
                            tt,
                            if valid_types.is_empty() {
                                "none configured".to_string()
                            } else {
                                valid_types.join(", ")
                            }
                        )
                    })?;
                Some(type_config.prefix.as_str())
            } else {
                None
            };

            let (slug, parent_id) = match parent {
                Some(pid) => {
                    let child_slug = server.db.next_child_id(pid, branch)?;
                    (child_slug, Some(pid.to_string()))
                }
                None => {
                    let slug = config.next_slug(&server.db, branch, false, type_prefix)?;
                    (slug, None)
                }
            };

            if !depends_on.is_empty() {
                if let Some(cycle) =
                    server
                        .db
                        .check_would_create_cycle(branch, &slug, &depends_on)?
                {
                    anyhow::bail!("Circular dependency detected: {}", cycle.join(" → "));
                }
            }

            let file_path = if let Some(p) = path_arg {
                let p = std::path::PathBuf::from(p);
                if p.is_absolute() {
                    p
                } else {
                    server.repo_root.join(p)
                }
            } else {
                config
                    .default_ticket_dir(&server.repo_root)
                    .join(format!("{slug}.task.md"))
            };

            if let Some(dir) = file_path.parent() {
                std::fs::create_dir_all(dir)?;
            }

            let dod = &server.config.ticket.definition_of_done;
            std::fs::write(
                &file_path,
                parser::new_ticket_content(
                    &slug,
                    &status,
                    parent_id.as_deref(),
                    false,
                    title,
                    &milestones,
                    &depends_on,
                    dod,
                    ticket_type.as_deref(),
                    None,
                )?,
            )?;

            let ticket = parser::parse_ticket_file(&file_path, branch)?;
            server.db.upsert_ticket(&ticket)?;

            let id = &ticket.id;
            let mut result = json!({
                "id": id,
                "slug": slug,
                "path": file_path.display().to_string()
            });
            if let Some(warning) = min_body_warning(&server.config, &ticket.description, &slug) {
                result["_warning"] = json!(warning);
            }
            Ok(result)
        }

        "move_ticket" | "set_status" => {
            let id = args["id"].as_str().unwrap_or("");
            let new_status = args["status"].as_str().unwrap_or("");

            if !server.config.is_valid_status(new_status) {
                anyhow::bail!("Invalid status '{new_status}'");
            }

            let ticket = get_or_import(&server.db, &server.repo_root, id, branch)?;
            parser::set_status_in_frontmatter(&ticket.path, new_status)?;
            let updated = parser::parse_ticket_file(&ticket.path, branch)?;
            server.db.upsert_ticket(&updated)?;

            // Run (full) workflow automations after the status change. This supports
            // custom statuses for next/blocked as well as auto-close-*/unblock etc.
            // (The legacy auto_derive was done-specific and hardcoded; now delegated.)
            let event = AutomationEvent::StatusBecame {
                new_status: new_status.to_string(),
            };
            let fields = ticket_to_fields(&updated);
            let applied = run_automations_after_mutation(
                &updated.id,
                &fields,
                &event,
                &server.config.workflow.automations,
                &server.db,
                branch,
                &server.config,
            )
            .unwrap_or_default();

            let parents: Vec<String> = applied
                .iter()
                .filter(|e| e.automation_code == "auto-close-parent")
                .map(|e| e.target_id.clone())
                .collect();
            let milestones: Vec<String> = applied
                .iter()
                .filter(|e| e.automation_code == "auto-close-milestone")
                .map(|e| e.target_id.clone())
                .collect();
            let auto_closed = json!({ "parents": parents, "milestones": milestones });

            Ok(json!({ "id": id, "status": new_status, "auto_closed": auto_closed }))
        }

        "delete_ticket" => {
            let id = args["id"].as_str().unwrap_or("");
            let ticket = get_or_import(&server.db, &server.repo_root, id, branch)?;
            std::fs::remove_file(&ticket.path)?;
            server.db.delete_ticket(id, branch)?;
            Ok(json!({ "deleted": id }))
        }

        "list_milestones" => {
            let milestones = server.db.query_tickets(&TicketFilter {
                branch: Some(branch.to_string()),
                is_milestone: Some(true),
                ..Default::default()
            })?;
            let cycle_ids = server.db.find_cycle_ids_and_affected(branch)?;
            let divergent_ids = server.db.find_divergent_ticket_ids()?;
            Ok(json!({
                "milestones": milestones.iter().map(|t| ticket_summary(t, &cycle_ids, &divergent_ids)).collect::<Vec<_>>()
            }))
        }

        "create_milestone" => {
            let title = args["title"].as_str().unwrap_or("Untitled milestone");
            let status = args["status"]
                .as_str()
                .unwrap_or(&server.config.statuses.default)
                .to_string();

            let config = server.config.clone();
            let slug = config.next_slug(&server.db, branch, true, None)?;

            let dir = config.default_ticket_dir(&server.repo_root);
            std::fs::create_dir_all(&dir)?;
            let path = dir.join(format!("{slug}.task.md"));
            std::fs::write(
                &path,
                parser::new_ticket_content(
                    &slug,
                    &status,
                    None,
                    false,
                    title,
                    &[],
                    &[],
                    &[],
                    Some("milestone"),
                    None,
                )?,
            )?;

            let ticket = parser::parse_ticket_file(&path, branch)?;
            server.db.upsert_ticket(&ticket)?;
            let id = &ticket.id;
            let mut result = json!({
                "id": id,
                "slug": slug,
                "path": path.display().to_string()
            });
            if let Some(warning) = min_body_warning(&server.config, &ticket.description, &slug) {
                result["_warning"] = json!(warning);
            }
            Ok(result)
        }

        "get_status" => {
            let id = args["id"].as_str().unwrap_or("");
            let ticket = get_or_import(&server.db, &server.repo_root, id, branch)?;
            Ok(json!({ "id": ticket.id, "slug": ticket.slug, "status": ticket.status }))
        }

        "index" => {
            let branches = git::list_local_branches(&server.repo_root)?;
            let mut count = 0;
            for b in &branches {
                count += server.db.reindex_branch(&server.repo_root, b)?;
            }
            Ok(json!({ "indexed": count, "branches": branches.len() }))
        }

        "board" => {
            let filter = TicketFilter {
                branch: Some(branch.to_string()),
                milestone_id: args["milestone"].as_str().map(str::to_string),
                is_milestone: Some(false),
                ..Default::default()
            };
            let all = server.db.query_tickets(&filter)?;
            let cycle_ids = server.db.find_cycle_ids_and_affected(branch)?;
            let divergent_ids = server.db.find_divergent_ticket_ids()?;
            let mut columns: serde_json::Map<String, Value> = serde_json::Map::new();
            for status in &server.config.statuses.list {
                if status == "archived" && !args["include_archived"].as_bool().unwrap_or(false) {
                    continue;
                }
                let col: Vec<_> = all
                    .iter()
                    .filter(|t| &t.status == status)
                    .map(|t| ticket_summary(t, &cycle_ids, &divergent_ids))
                    .collect();
                columns.insert(status.clone(), json!(col));
            }
            Ok(json!({"columns": columns}))
        }

        "find_ticket_commits" => {
            // Accept either "id" (string) or "ids" (array of strings)
            let raw_ids: Vec<String> = if let Some(arr) = args["ids"].as_array() {
                arr.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            } else if let Some(s) = args["id"].as_str() {
                if s.is_empty() {
                    vec![]
                } else {
                    vec![s.to_string()]
                }
            } else {
                vec![]
            };
            if raw_ids.is_empty() {
                anyhow::bail!("At least one ticket ID or slug is required");
            }

            let max_count = args["max_count"].as_u64().map(|n| n as usize);

            // Resolve each ID (UUID first, then slug)
            let mut tickets = Vec::new();
            let mut all_descendant_ids: std::collections::HashSet<String> =
                std::collections::HashSet::new();
            for query in &raw_ids {
                let ticket = match server.db.get_ticket(query, branch) {
                    Ok(t) => t,
                    Err(ticketry_core::Error::NotFound(_)) => {
                        let slug_matches = server.db.get_tickets_by_slug(query, branch)?;
                        if slug_matches.is_empty() {
                            anyhow::bail!("Ticket '{query}' not found on branch '{branch}'");
                        }
                        if slug_matches.len() > 1 {
                            anyhow::bail!(
                                "Ambiguous slug '{query}': {} tickets match. Use a UUID.",
                                slug_matches.len()
                            );
                        }
                        slug_matches.into_iter().next().unwrap()
                    }
                    Err(e) => return Err(e.into()),
                };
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
                max_count,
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

        "thread_show" => {
            let query = args["id"].as_str().unwrap_or("");
            let caller_name = args["agent"].as_str().map(str::to_string);
            let ticket = get_or_import(&server.db, &server.repo_root, query, branch)?;

            let rel_path = ticket
                .path
                .strip_prefix(&server.repo_root)
                .map_err(|_| anyhow::anyhow!("Ticket path is not within repo root"))?;
            let file_path = rel_path
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("Non-UTF-8 ticket path"))?;

            let agent = if let Some(ref raw) = caller_name {
                ticketry_core::resolve_agent_identity(Some(raw))?
            } else {
                ticketry_core::resolve_agent_identity(None)?
            };
            let caller = agent.0;

            let spans = ticketry_core::word_level_blame(&server.repo_root, file_path)?;
            let lines = ticketry_core::build_thread_lines(&ticket.description, &spans, &caller);
            let utterances = ticketry_core::build_thread_view(&ticket.description, &spans, &caller);
            let is_assignee =
                ticketry_core::caller_is_assignee(&caller, ticket.assignee.as_deref());

            let authors = ticketry_core::list_thread_authors(&server.repo_root, file_path)?;

            Ok(json!({
                "ticket_id": ticket.id,
                "ticket_slug": ticket.slug,
                "ticket_title": ticket.title,
                "file_path": ticket.path.display().to_string(),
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

        "thread_history" => {
            let query = args["id"].as_str().unwrap_or("");
            let ticket = get_or_import(&server.db, &server.repo_root, query, branch)?;

            let rel_path = ticket
                .path
                .strip_prefix(&server.repo_root)
                .map_err(|_| anyhow::anyhow!("Ticket path is not within repo root"))?;
            let file_path = rel_path
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("Non-UTF-8 ticket path"))?;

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

        other => anyhow::bail!("Unknown tool: {other}"),
    }
}

fn ticket_summary(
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
    });
    if divergent_ids.contains(&t.id) {
        v["divergent"] = json!(true);
    }
    if let Some(w) = cycle_warning(&t.id, cycle_ids) {
        v["_warning"] = json!(w);
    }
    v
}

fn cycle_warning(id: &str, cycle_ids: &std::collections::HashSet<String>) -> Option<String> {
    if cycle_ids.contains(id) {
        Some(format!(
            "Circular dependency detected: ticket {id} or one of its ancestors is part of a dependency cycle"
        ))
    } else {
        None
    }
}

/// Build a warning string if the ticket body is shorter than the configured minimum.
fn min_body_warning(config: &Config, body: &str, slug: &str) -> Option<String> {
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
fn resolve_milestone_optional(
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

fn tools_manifest() -> Value {
    json!([
        {
            "name": "list_tickets",
            "description": "List tickets. Use mode='next' for unblocked, mode='blocked' for blocked, or pass a query for text search.",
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
            "description": "Get a single ticket by ID.",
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
            "description": "Show kanban board grouped by status.",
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
            "description": "Show the conversation thread for a ticket with word-level git-blame attribution. No signatures or formatting voices — git blame IS the attribution layer. Use agent parameter to set perspective (utterances from the calling agent are marked as [you]). Agent identity falls back to GIT_AUTHOR_NAME env var or git config.",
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

// ── Main loop ────────────────────────────────────────────────────────────────

fn main() -> Result<()> {
    ticketry_core::log::init(false);

    let server = Server::open()?;
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());

    for line in stdin.lock().lines() {
        let line = line?;
        if line.is_empty() {
            continue;
        }

        let response = match serde_json::from_str::<Request>(&line) {
            Err(e) => Response::err(Value::Null, -32700, format!("Parse error: {e}")),
            Ok(req) => {
                let id = req.id.unwrap_or(Value::Null);
                let params = req.params.unwrap_or(Value::Null);
                match dispatch(&server, &req.method, &params) {
                    Ok(result) => Response::ok(id, result),
                    Err(e) => Response::err(id, -32603, e.to_string()),
                }
            }
        };

        let json = serde_json::to_string(&response)?;
        writeln!(out, "{json}")?;
        out.flush()?;
    }

    Ok(())
}
