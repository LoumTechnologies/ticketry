mod board;
mod create_milestone;
mod create_ticket;
mod delete_ticket;
mod find_commits;
mod get_status;
mod get_ticket;
mod index;
mod list_milestones;
mod list_tickets;
mod set_status;
mod thread;

use anyhow::Result;
use ticketry_core::{parser, Database, Ticket};

pub(crate) use board::handle_board;
pub(crate) use create_milestone::handle_create_milestone;
pub(crate) use create_ticket::handle_create_ticket;
pub(crate) use delete_ticket::handle_delete_ticket;
pub(crate) use find_commits::handle_find_ticket_commits;
pub(crate) use get_status::handle_get_status;
pub(crate) use get_ticket::handle_get_ticket;
pub(crate) use index::handle_index;
pub(crate) use list_milestones::handle_list_milestones;
pub(crate) use list_tickets::handle_list_tickets;
pub(crate) use set_status::handle_set_status;
pub(crate) use thread::{handle_thread_history, handle_thread_show};

/// Fetch a ticket by ID, importing it from another branch if absent from current branch.
pub(crate) fn get_or_import(
    db: &Database,
    repo_root: &std::path::Path,
    id: &str,
    branch: &str,
) -> Result<Ticket> {
    match db.get_ticket(id, branch) {
        Ok(t) => Ok(t),
        Err(ticketry_core::Error::NotFound(_)) => {
            let path = ticketry_core::import_ticket_from_branch(db, repo_root, id, branch)?;
            let ticket = parser::parse_ticket_file(&path, branch)?;
            db.upsert_ticket(&ticket)?;
            Ok(ticket)
        }
        Err(e) => Err(e.into()),
    }
}

/// Resolve a ticket by UUID or slug; bails on ambiguous slug or not found.
pub(crate) fn resolve_ticket_strict(db: &Database, branch: &str, query: &str) -> Result<Ticket> {
    match db.get_ticket(query, branch) {
        Ok(t) => Ok(t),
        Err(ticketry_core::Error::NotFound(_)) => {
            let slug_matches = db.get_tickets_by_slug(query, branch)?;
            if slug_matches.is_empty() {
                anyhow::bail!("Ticket '{query}' not found on branch '{branch}'");
            }
            if slug_matches.len() > 1 {
                anyhow::bail!(
                    "Ambiguous slug '{query}': {} tickets match. Use a UUID.",
                    slug_matches.len()
                );
            }
            Ok(slug_matches.into_iter().next().ok_or_else(|| {
                anyhow::anyhow!("internal error: expected exactly one slug match for '{query}'")
            })?)
        }
        Err(e) => Err(e.into()),
    }
}
