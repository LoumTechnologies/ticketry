use anyhow::{bail, Result};
use clap::Args;
use ticketry_core::{workflow::ProposedChange, Database, Ticket};

#[derive(Args)]
pub struct StatusArgs {
    /// Ticket ID or slug to get/set status for
    pub id: String,

    /// New status to set (omit to read current status only)
    pub status: Option<String>,

    /// Plain text output without colour
    #[arg(long)]
    pub plain: bool,
}

pub fn run(args: StatusArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;

    match args.status {
        // ── Get-only mode: `ticketry status <id>` ──────────────────────────
        None => {
            let ticket = resolve_ticket(&db, &repo_root, &args.id, &branch)?;
            if args.plain {
                println!("{}", ticket.status);
            } else {
                use colored::Colorize;
                let status_str = match ticket.status.as_str() {
                    "done" => ticket.status.green(),
                    "in-progress" => ticket.status.yellow(),
                    "blocked" => ticket.status.red(),
                    _ => ticket.status.normal(),
                };
                println!("{}: {}", ticket.slug.cyan(), status_str);
            }
        }
        // ── Set mode: `ticketry status <id> <status>` ──────────────────────
        Some(ref new_status) => {
            if !config.is_valid_status(new_status) {
                bail!(
                    "Invalid status '{}'. Valid statuses: {}",
                    new_status,
                    config.statuses.list.join(", ")
                );
            }

            let ticket = resolve_ticket(&db, &repo_root, &args.id, &branch)?;

            if ticket.status == *new_status {
                println!(
                    "Ticket '{}' is already in status '{}'",
                    ticket.slug, new_status
                );
                return Ok(());
            }

            // Evaluate workflow rules before writing.
            let change = ProposedChange::StatusTransition {
                from: ticket.status.clone(),
                to: new_status.clone(),
            };
            if super::workflow_guard::check_violations(&ticket, &change, &config) {
                bail!("Workflow rule violation(s) blocked the status change.");
            }

            super::move_::apply_move(&ticket, new_status, &db, &branch)?;
            println!("{}: '{}' → '{}'", ticket.slug, ticket.status, new_status);

            // Auto-derive parent and milestone state.
            if new_status == "done" {
                match db.auto_derive_parent_and_milestone(&branch, &ticket.id) {
                    Ok((parents, milestones)) => {
                        for pid in &parents {
                            // Look up slug for the message.
                            if let Ok(pt) = db.get_ticket(pid, &branch) {
                                let child_count = db
                                    .query_tickets(&ticketry_core::TicketFilter {
                                        branch: Some(branch.clone()),
                                        parent_id: Some(pid.clone()),
                                        ..Default::default()
                                    })
                                    .map(|c| c.len())
                                    .unwrap_or(0);
                                println!(
                                    "  ↳ Parent {} auto-closed (all {} children done)",
                                    pt.slug, child_count
                                );
                            }
                        }
                        for mid in &milestones {
                            if let Ok(mt) = db.get_ticket(mid, &branch) {
                                println!(
                                    "  ↳ Milestone {} auto-closed (all tickets done)",
                                    mt.slug
                                );
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("Warning: auto-derive failed: {}", e);
                    }
                }
            }
        }
    }

    Ok(())
}

/// Resolve a ticket by ID (UUID) or slug, handling slug collisions.
pub fn resolve_ticket(
    db: &Database,
    repo_root: &std::path::Path,
    id_or_slug: &str,
    branch: &str,
) -> Result<Ticket> {
    // Try UUID lookup first.
    match db.get_ticket(id_or_slug, branch) {
        Ok(t) => Ok(t),
        Err(ticketry_core::Error::NotFound(_)) => {
            // Try slug lookup.
            let matches = db.get_tickets_by_slug(id_or_slug, branch)?;
            match matches.len() {
                0 => {
                    // Try cross-branch import as last resort.
                    super::get_ticket_or_import(db, repo_root, id_or_slug, branch)
                }
                1 => Ok(matches.into_iter().next().unwrap()),
                n => {
                    // Ambiguous: show all matches and bail.
                    eprintln!("{} tickets have slug '{}':", n, id_or_slug);
                    for t in &matches {
                        eprintln!("  {}  {}", t.id, t.title);
                    }
                    bail!(
                        "Ambiguous slug '{}'. Use the full UUID to disambiguate.",
                        id_or_slug
                    );
                }
            }
        }
        Err(e) => Err(e.into()),
    }
}
