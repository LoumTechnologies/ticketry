use anyhow::{bail, Result};
use clap::Args;
use ticketry_core::{parser, Database, Ticket};

#[derive(Args)]
pub struct MoveArgs {
    /// Ticket ID to move
    pub id: String,

    /// Target status
    pub status: String,
}

pub fn run(args: MoveArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;

    if !config.is_valid_status(&args.status) {
        bail!(
            "Invalid status '{}'. Valid statuses: {}",
            args.status,
            config.statuses.list.join(", ")
        );
    }

    let ticket = super::get_ticket_or_import(&db, &repo_root, &args.id, &branch)
        .map_err(|_| anyhow::anyhow!("Ticket '{}' not found on branch '{}'", args.id, branch))?;

    if ticket.status == args.status {
        println!("Ticket '{}' is already in status '{}'", args.id, args.status);
        return Ok(());
    }

    apply_move(&ticket, &args.status, &db, &branch)?;
    println!("Moved {} from '{}' → '{}'", args.id, ticket.status, args.status);
    Ok(())
}

/// Update a ticket's status by editing its frontmatter in-place (no file rename).
pub fn apply_move(
    ticket: &Ticket,
    new_status: &str,
    db: &Database,
    branch: &str,
) -> Result<()> {
    parser::set_status_in_frontmatter(&ticket.path, new_status)?;
    let updated = parser::parse_ticket_file(&ticket.path, branch)?;
    db.upsert_ticket(&updated)?;
    Ok(())
}
