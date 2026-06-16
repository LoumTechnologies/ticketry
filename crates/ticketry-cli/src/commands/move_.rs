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
    eprintln!("⚠ `ticketry move` is deprecated, use `ticketry status` instead.");
    let (repo_root, config, db, branch) = super::open_db()?;
    let repo = repo_root.clone();

    if !config.is_valid_status(&args.status) {
        bail!(
            "Invalid status '{}'. Valid statuses: {}",
            args.status,
            config.statuses.list.join(", ")
        );
    }

    let ticket = super::status::resolve_ticket(&db, &repo_root, &args.id, &branch)?;

    if ticket.status == args.status {
        println!(
            "Ticket '{}' is already in status '{}'",
            ticket.slug, args.status
        );
        return Ok(());
    }

    apply_move(&ticket, &args.status, &db, &branch)?;
    println!(
        "Moved {} from '{}' → '{}'",
        ticket.slug, ticket.status, args.status
    );

    // Fire for any status so that user-defined automations on custom
    // statuses (or non-done transitions) are respected (task-106).
    super::automations::fire_after_status_change(&ticket.id, &config, &db, &branch, &repo);

    Ok(())
}

/// Update a ticket's status by editing its frontmatter in-place (no file rename).
pub fn apply_move(ticket: &Ticket, new_status: &str, db: &Database, branch: &str) -> Result<()> {
    parser::set_status_in_frontmatter(&ticket.path, new_status)?;
    let updated = parser::parse_ticket_file(&ticket.path, branch)?;
    db.upsert_ticket(&updated)?;
    Ok(())
}
