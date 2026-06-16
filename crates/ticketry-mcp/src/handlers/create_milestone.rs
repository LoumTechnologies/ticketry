use anyhow::Result;
use serde_json::{json, Value};
use ticketry_core::parser;

use crate::args::CreateMilestoneArgs;
use crate::rpc::Server;
use crate::tools::min_body_warning;

pub(crate) fn handle_create_milestone(
    server: &Server,
    args: &Value,
    branch: &str,
) -> Result<Value> {
    let args = CreateMilestoneArgs::from_value(args)?;
    let title = args.title_or_default();
    let status = args
        .status
        .as_deref()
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
