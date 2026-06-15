use anyhow::Result;
use clap::Args;
use colored::Colorize;
use ticketry_core::{parser, workflow::ProposedChange};

#[derive(Args)]
pub struct EditArgs {
    /// Ticket ID to edit
    pub id: String,
}

pub fn run(args: EditArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;

    let ticket = super::get_ticket_or_import(&db, &repo_root, &args.id, &branch)
        .map_err(|_| anyhow::anyhow!("Ticket '{}' not found on branch '{}'", args.id, branch))?;

    // Snapshot the pre-edit state so we can detect what changed.
    let before_status = ticket.status.clone();
    let path = ticket.path.clone();

    loop {
        super::new::open_in_editor(&path)?;

        let updated = parser::parse_ticket_file(&path, &branch)?;

        // Build proposed changes and evaluate rules.
        // Priority: status transition takes precedence; field changes are secondary.
        let changes = collect_changes(&before_status, &updated);
        let mut has_error = false;
        for change in &changes {
            if super::workflow_guard::check_violations(&ticket, change, &config) {
                has_error = true;
            }
        }
        // task-92: field schema guard
        if super::workflow_guard::check_field_schema_violations(&updated, &config) {
            has_error = true;
        }
        // task-99: body heading rule guard
        if super::workflow_guard::check_body_rule_violations(&updated, &config) {
            has_error = true;
        }
        // task-93: hierarchy enforcement — validate allowed_children when parent_id changes
        if updated.parent_id != ticket.parent_id {
            if let Some(ref pid) = updated.parent_id {
                match db.get_ticket(pid, &branch) {
                    Ok(parent_ticket) => {
                        if super::workflow_guard::check_hierarchy_violation(
                            parent_ticket.ticket_type.as_deref(),
                            updated.ticket_type.as_deref(),
                            &config,
                        ) {
                            has_error = true;
                        }
                    }
                    Err(_) => {
                        eprintln!(
                            "error[HIERARCHY]: parent ticket '{}' not found on branch '{}'",
                            pid, branch
                        );
                        has_error = true;
                    }
                }
            }
        }

        if !has_error {
            // All clear — write through.
            db.upsert_ticket(&updated)?;
            println!("Updated {}", args.id);

            let cycle_ids = db.find_cycle_ids_and_affected(&branch)?;
            if cycle_ids.contains(&args.id) {
                eprintln!(
                    "{} {} is now involved in a circular dependency — review its depends_on field",
                    "WARNING:".red().bold(),
                    args.id
                );
            }
            return Ok(());
        }

        // Errors found: prompt the user.
        eprint!("Abort edit (a) or re-open editor (e)? [a/e]: ");
        let choice = read_line()?.trim().to_lowercase();
        match choice.as_str() {
            "e" | "edit" => {
                // Loop: re-open the editor with the (already written) draft file.
                continue;
            }
            _ => {
                // Abort: restore the original file from what was on disk before
                // the editor opened — we need the pre-edit content.
                // The simplest safe approach: re-render from the original `ticket`.
                let original_content = parser::render_ticket(&ticket);
                std::fs::write(&path, original_content)?;
                anyhow::bail!("Edit aborted due to workflow rule violation(s).");
            }
        }
    }
}

/// Derive the set of [`ProposedChange`]s implied by editing a ticket.
///
/// Only the status transition is wired to `on_transition_to` rules; other
/// field mutations produce `FieldSet` entries (which the current evaluator
/// skips, but are included so future guards can fire on them).
fn collect_changes(before_status: &str, updated: &ticketry_core::Ticket) -> Vec<ProposedChange> {
    let mut changes = Vec::new();

    // Status change.
    if updated.status != before_status {
        changes.push(ProposedChange::StatusTransition {
            from: before_status.to_string(),
            to: updated.status.clone(),
        });
    }

    // Field-level changes: include standard scalar fields that rules might guard.
    // FieldSet currently produces no on_transition_to violations, but including
    // them keeps the door open for future field-level rules.
    if let Some(ref v) = updated.assignee {
        changes.push(ProposedChange::FieldSet {
            name: "assignee".to_string(),
            value: serde_json::Value::String(v.clone()),
        });
    }
    if let Some(ref v) = updated.ticket_type {
        changes.push(ProposedChange::FieldSet {
            name: "ticket_type".to_string(),
            value: serde_json::Value::String(v.clone()),
        });
    }

    changes
}

/// Read a single line from stdin.
fn read_line() -> Result<String> {
    let mut buf = String::new();
    std::io::stdin()
        .read_line(&mut buf)
        .map_err(|e| anyhow::anyhow!("Failed to read input: {e}"))?;
    Ok(buf)
}
