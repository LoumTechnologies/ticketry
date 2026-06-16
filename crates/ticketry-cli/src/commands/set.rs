use anyhow::Result;
use chrono::Utc;
use clap::{Args, Subcommand};
use ticketry_core::{parser, workflow::ProposedChange};

use super::note::read_text_or_stdin;

#[derive(Args)]
pub struct SetArgs {
    /// Ticket ID
    pub id: String,

    #[command(subcommand)]
    pub cmd: SetCmd,
}

#[derive(Subcommand)]
pub enum SetCmd {
    /// Set the implementation plan
    Plan {
        /// Plan text (use '-' to read from stdin)
        text: String,
    },
    /// Set the final completion summary
    Summary {
        /// Summary text (use '-' to read from stdin)
        text: String,
    },
}

pub fn run(args: SetArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;

    let t = super::get_ticket_or_import(&db, &repo_root, &args.id, &branch)
        .map_err(|_| anyhow::anyhow!("Ticket '{}' not found on branch '{}'", args.id, branch))?;
    let mut ticket = parser::parse_ticket_file(&t.path, &branch)?;

    match args.cmd {
        SetCmd::Plan { text } => {
            let body = read_text_or_stdin(&text)?;
            let trimmed = body.trim().to_string();

            // Evaluate rules before writing.
            let change = ProposedChange::FieldSet {
                name: "plan".to_string(),
                value: serde_json::Value::String(trimmed.clone()),
            };
            if super::workflow_guard::check_violations(&ticket, &change, &config) {
                anyhow::bail!("Workflow rule violation(s) blocked the field set.");
            }
            // task-92: field schema guard (validates ticket's existing extra fields).
            if super::workflow_guard::check_field_schema_violations(&ticket, &config) {
                anyhow::bail!("Field schema violation(s) blocked the field set.");
            }

            let before = ticket.clone();
            ticket.plan = Some(trimmed);
            ticket.updated_at = Utc::now();
            let content = parser::render_ticket(&ticket)?;
            std::fs::write(&ticket.path, content)?;
            db.upsert_ticket(&ticket)?;
            println!("Plan updated for {}", args.id);
            super::automations::fire_after_changes(
                &ticket.id,
                &before,
                &[change],
                &config,
                &db,
                &branch,
                &repo_root,
            );
        }

        SetCmd::Summary { text } => {
            let body = read_text_or_stdin(&text)?;
            let trimmed = body.trim().to_string();

            // Evaluate rules before writing.
            let change = ProposedChange::FieldSet {
                name: "final_summary".to_string(),
                value: serde_json::Value::String(trimmed.clone()),
            };
            if super::workflow_guard::check_violations(&ticket, &change, &config) {
                anyhow::bail!("Workflow rule violation(s) blocked the field set.");
            }
            // task-92: field schema guard (validates ticket's existing extra fields).
            if super::workflow_guard::check_field_schema_violations(&ticket, &config) {
                anyhow::bail!("Field schema violation(s) blocked the field set.");
            }

            let before = ticket.clone();
            ticket.final_summary = Some(trimmed);
            ticket.updated_at = Utc::now();
            let content = parser::render_ticket(&ticket)?;
            std::fs::write(&ticket.path, content)?;
            db.upsert_ticket(&ticket)?;
            println!("Summary updated for {}", args.id);
            super::automations::fire_after_changes(
                &ticket.id,
                &before,
                &[change],
                &config,
                &db,
                &branch,
                &repo_root,
            );
        }
    }

    Ok(())
}
