use anyhow::{bail, Result};
use clap::Args;
use ticketry_core::parser;

#[derive(Args)]
pub struct EditArgs {
    /// Ticket ID to edit
    pub id: String,
}

pub fn run(args: EditArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;
    let work_dir = repo_root.join("work");

    let ticket = match db.get_ticket(&args.id, &branch) {
        Ok(t) => t,
        Err(ticketry_core::Error::NotFound(_)) => {
            bail!("Ticket '{}' not found on branch '{}'", args.id, branch)
        }
        Err(e) => return Err(e.into()),
    };

    super::new::open_in_editor(&ticket.path)?;

    let updated = parser::parse_ticket_file(&ticket.path, &work_dir, &branch, &config)?;
    db.upsert_ticket(&updated)?;

    println!("Updated {}", args.id);
    Ok(())
}
