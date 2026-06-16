use anyhow::{bail, Result};
use chrono::Utc;
use clap::{Args, Subcommand};
use ticketry_core::parser;

#[derive(Args)]
pub struct RefArgs {
    /// Ticket ID
    pub id: String,

    #[command(subcommand)]
    pub cmd: RefCmd,
}

#[derive(Subcommand)]
pub enum RefCmd {
    /// Add a reference (URL or file path)
    Add {
        /// URL or path to add
        reference: String,
    },
    /// Remove a reference by 1-based index
    Rm {
        /// Reference number shown in `ticketry show`
        n: usize,
    },
}

pub fn run(args: RefArgs) -> Result<()> {
    let (repo_root, _config, db, branch) = super::open_db()?;

    let t = super::get_ticket_or_import(&db, &repo_root, &args.id, &branch)
        .map_err(|_| anyhow::anyhow!("Ticket '{}' not found on branch '{}'", args.id, branch))?;
    let mut ticket = parser::parse_ticket_file(&t.path, &branch)?;

    match args.cmd {
        RefCmd::Add { reference } => {
            ticket.references.push(reference.clone());
            ticket.updated_at = Utc::now();
            let content = parser::render_ticket(&ticket)?;
            std::fs::write(&ticket.path, content)?;
            db.upsert_ticket(&ticket)?;
            println!("Added reference: {reference}");
        }

        RefCmd::Rm { n } => {
            if n == 0 || n > ticket.references.len() {
                bail!(
                    "Reference {} out of range (ticket has {} references)",
                    n,
                    ticket.references.len()
                );
            }
            let removed = ticket.references.remove(n - 1);
            ticket.updated_at = Utc::now();
            let content = parser::render_ticket(&ticket)?;
            std::fs::write(&ticket.path, content)?;
            db.upsert_ticket(&ticket)?;
            println!("Removed reference: {removed}");
        }
    }

    Ok(())
}
