use anyhow::{bail, Result};
use clap::Args;
use ticketry_core::{workflow::ProposedChange, Database, Ticket, TicketFilter};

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

            // Fire for any status so that user-defined automations on custom
            // statuses (or non-done transitions) are respected (task-106).
            super::automations::fire_after_status_change(
                &ticket.id, &config, &db, &branch, &repo_root,
            );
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
                    if is_numeric_alias(id_or_slug) {
                        let numeric_matches = resolve_numeric_alias(db, branch, id_or_slug)?;
                        return match numeric_matches.len() {
                            0 => super::get_ticket_or_import(db, repo_root, id_or_slug, branch),
                            1 => Ok(numeric_matches.into_iter().next().unwrap()),
                            _ => {
                                print_numeric_alias_ambiguity(id_or_slug, &numeric_matches);
                                bail!(
                                    "Ambiguous numeric alias '{}'. Use an exact slug or UUID.",
                                    id_or_slug
                                );
                            }
                        };
                    }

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

fn is_numeric_alias(id_or_slug: &str) -> bool {
    !id_or_slug.is_empty() && id_or_slug.chars().all(|c| c.is_ascii_digit())
}

fn resolve_numeric_alias(db: &Database, branch: &str, alias: &str) -> Result<Vec<Ticket>> {
    let tickets = db.query_tickets(&TicketFilter {
        branch: Some(branch.to_string()),
        ..Default::default()
    })?;

    Ok(tickets
        .into_iter()
        .filter(|ticket| slug_matches_numeric_alias(&ticket.slug, alias))
        .collect())
}

fn slug_matches_numeric_alias(slug: &str, alias: &str) -> bool {
    let Some((prefix, suffix)) = slug.rsplit_once('-') else {
        return false;
    };
    !prefix.is_empty() && !prefix.contains('.') && suffix == alias
}

fn print_numeric_alias_ambiguity(alias: &str, matches: &[Ticket]) {
    println!(
        "Ambiguous numeric alias '{}'. Use an exact slug or UUID.",
        alias
    );
    println!("Candidates:");

    let mut candidates: Vec<&Ticket> = matches.iter().collect();
    candidates.sort_by(|a, b| a.slug.cmp(&b.slug));

    for ticket in candidates.iter().take(5) {
        println!(
            "  {}  [{}] {}",
            ticket.slug,
            ticket.status,
            preview_text(&ticket.title, 48)
        );
    }

    if candidates.len() > 5 {
        println!("  ... and {} more", candidates.len() - 5);
    }
}

fn preview_text(text: &str, max_chars: usize) -> String {
    let mut preview: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        preview.push_str("...");
    }
    preview
}
