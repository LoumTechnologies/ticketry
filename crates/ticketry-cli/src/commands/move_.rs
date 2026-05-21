use anyhow::{bail, Result};
use clap::Args;
use std::path::Path;
use ticketry_core::{parser, Config, Database, Ticket};

#[derive(Args)]
pub struct MoveArgs {
    /// Ticket ID to move
    pub id: String,

    /// Target status
    pub status: String,
}

pub fn run(args: MoveArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;
    let work_dir = repo_root.join("work");

    if !config.is_valid_status(&args.status) {
        bail!(
            "Invalid status '{}'. Valid statuses: {}",
            args.status,
            config.statuses.list.join(", ")
        );
    }

    let ticket = match db.get_ticket(&args.id, &branch) {
        Ok(t) => t,
        Err(ticketry_core::Error::NotFound(_)) => {
            bail!("Ticket '{}' not found on branch '{}'", args.id, branch)
        }
        Err(e) => return Err(e.into()),
    };

    if ticket.status == args.status {
        println!("Ticket '{}' is already in status '{}'", args.id, args.status);
        return Ok(());
    }

    apply_move(&ticket, &args.status, &work_dir, &config, &db, &branch)?;
    println!("Moved {} from '{}' → '{}'", args.id, ticket.status, args.status);
    Ok(())
}

/// Move `ticket` to `new_status`, updating the filesystem and index.
pub fn apply_move(
    ticket: &Ticket,
    new_status: &str,
    work_dir: &Path,
    config: &Config,
    db: &Database,
    branch: &str,
) -> Result<()> {
    let new_dir = work_dir.join(new_status);
    std::fs::create_dir_all(&new_dir)?;
    let new_path = new_dir.join(ticket.path.file_name().unwrap());

    if new_path.exists() {
        bail!("A ticket file already exists at {}", new_path.display());
    }

    std::fs::rename(&ticket.path, &new_path)?;
    db.delete_ticket(&ticket.id, branch)?;
    let updated = parser::parse_ticket_file(&new_path, work_dir, branch, config)?;
    db.upsert_ticket(&updated)?;
    Ok(())
}
