use anyhow::{bail, Result};
use chrono::Utc;
use clap::{Args, Subcommand};
use ticketry_core::parser;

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
    let work_dir = repo_root.join("work");

    let ticket = match db.get_ticket(&args.id, &branch) {
        Ok(t) => t,
        Err(ticketry_core::Error::NotFound(_)) => {
            bail!("Ticket '{}' not found on branch '{}'", args.id, branch)
        }
        Err(e) => return Err(e.into()),
    };

    let mut ticket = parser::parse_ticket_file(&ticket.path, &work_dir, &branch, &config)?;

    match args.cmd {
        SetCmd::Plan { text } => {
            let body = read_text_or_stdin(&text)?;
            ticket.plan = Some(body.trim().to_string());
            ticket.updated_at = Utc::now();
            let content = parser::render_ticket(&ticket);
            std::fs::write(&ticket.path, content)?;
            db.upsert_ticket(&ticket)?;
            println!("Plan updated for {}", args.id);
        }

        SetCmd::Summary { text } => {
            let body = read_text_or_stdin(&text)?;
            ticket.final_summary = Some(body.trim().to_string());
            ticket.updated_at = Utc::now();
            let content = parser::render_ticket(&ticket);
            std::fs::write(&ticket.path, content)?;
            db.upsert_ticket(&ticket)?;
            println!("Summary updated for {}", args.id);
        }
    }

    Ok(())
}
