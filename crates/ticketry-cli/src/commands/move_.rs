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

    // Auto-derive parent and milestone state.
    if args.status == "done" {
        match db.auto_derive_parent_and_milestone(&branch, &ticket.id) {
            Ok((parents, milestones)) => {
                for pid in &parents {
                    if let Ok(pt) = db.get_ticket(pid, &branch) {
                        println!("  ↳ Parent {} auto-closed (all children done)", pt.slug);
                    }
                }
                for mid in &milestones {
                    if let Ok(mt) = db.get_ticket(mid, &branch) {
                        println!("  ↳ Milestone {} auto-closed (all tickets done)", mt.slug);
                    }
                }
            }
            Err(e) => {
                eprintln!("Warning: auto-derive failed: {}", e);
            }
        }
    }

    Ok(())
}

/// Update a ticket's status by editing its frontmatter in-place (no file rename).
pub fn apply_move(ticket: &Ticket, new_status: &str, db: &Database, branch: &str) -> Result<()> {
    parser::set_status_in_frontmatter(&ticket.path, new_status)?;
    let updated = parser::parse_ticket_file(&ticket.path, branch)?;
    db.upsert_ticket(&updated)?;
    Ok(())
}
