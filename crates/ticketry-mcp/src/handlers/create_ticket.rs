use anyhow::Result;
use serde_json::{json, Value};

use crate::args::CreateTicketArgs;
use crate::rpc::Server;
use crate::tools::min_body_warning;
use ticketry_core::parser;

pub(crate) fn handle_create_ticket(server: &Server, args: &Value, branch: &str) -> Result<Value> {
    let args = CreateTicketArgs::from_value(args)?;
    let title = args.title_or_default().to_string();
    let status = args
        .status
        .as_deref()
        .unwrap_or(&server.config.statuses.default)
        .to_string();
    let milestones = args.milestones;
    let depends_on = args.depends_on;
    let ticket_type = args
        .ticket_type
        .or_else(|| server.config.ticket.default_type.clone());

    let config = server.config.clone();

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

    let (slug, parent_id) = match args.parent.as_deref() {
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
        if let Some(cycle) = server
            .db
            .check_would_create_cycle(branch, &slug, &depends_on)?
        {
            anyhow::bail!("Circular dependency detected: {}", cycle.join(" → "));
        }
    }

    // task-127: resolve milestone references (slug or UUID) to milestone UUIDs.
    // new_ticket_content writes them canonically as relations.contains, the form
    // the indexer joins on, so membership links and no MILESTONE_MIGRATION warning
    // fires.
    let mut milestone_ids: Vec<String> = Vec::with_capacity(milestones.len());
    for reference in &milestones {
        let resolved = match server.db.resolve_milestone_slug(branch, reference)? {
            Some(uuid) => uuid,
            None => match server.db.get_ticket(reference, branch) {
                Ok(t) if t.is_milestone => t.id,
                Ok(_) => anyhow::bail!("'{}' is not a milestone", reference),
                Err(_) => anyhow::bail!("Milestone '{}' not found", reference),
            },
        };
        if !milestone_ids.contains(&resolved) {
            milestone_ids.push(resolved);
        }
    }

    let file_path = if let Some(ref p) = args.path {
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
            &title,
            &milestone_ids,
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
