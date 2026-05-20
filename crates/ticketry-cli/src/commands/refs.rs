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
        RefCmd::Add { reference } => {
            ticket.references.push(reference.clone());
            ticket.updated_at = Utc::now();
            let content = parser::render_ticket(&ticket);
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
            let content = parser::render_ticket(&ticket);
            std::fs::write(&ticket.path, content)?;
            db.upsert_ticket(&ticket)?;
            println!("Removed reference: {removed}");
        }
    }

    Ok(())
}
