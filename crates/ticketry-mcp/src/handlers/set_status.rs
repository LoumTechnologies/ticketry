use anyhow::Result;
use serde_json::{json, Value};
use ticketry_core::{
    parser,
    workflow::{run_automations_after_mutation, ticket_to_fields, AutomationEvent},
};

use crate::args::SetStatusArgs;
use crate::handlers::get_or_import;
use crate::rpc::Server;

pub(crate) fn handle_set_status(server: &Server, args: &Value, branch: &str) -> Result<Value> {
    let args = SetStatusArgs::from_value(args)?;
    let id = &args.id;
    let new_status = &args.status;

    if !server.config.is_valid_status(new_status) {
        anyhow::bail!("Invalid status '{new_status}'");
    }

    let ticket = get_or_import(&server.db, &server.repo_root, id, branch)?;
    parser::set_status_in_frontmatter(&ticket.path, new_status)?;
    let updated = parser::parse_ticket_file(&ticket.path, branch)?;
    server.db.upsert_ticket(&updated)?;

    let event = AutomationEvent::StatusBecame {
        new_status: new_status.to_string(),
    };
    let fields = ticket_to_fields(&updated);
    let applied = match run_automations_after_mutation(
        &updated.id,
        &fields,
        &event,
        &server.config.workflow.automations,
        &server.db,
        branch,
        &server.config,
    ) {
        Ok(applied) => applied,
        Err(e) => {
            tracing::warn!(
                ticket_id = %updated.id,
                error = %e,
                "automation run failed after status mutation"
            );
            vec![]
        }
    };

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
