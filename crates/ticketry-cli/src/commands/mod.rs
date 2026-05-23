pub mod ac;
pub mod mcp_setup;
pub mod archive;
pub mod board;
pub mod delete;
pub mod demote;
pub mod edit;
pub mod init;
pub mod list;
pub mod migrate;
pub mod milestone;
pub mod move_;
pub mod new;
pub mod note;
pub mod promote;
pub mod refs;
pub mod search;
pub mod set;
pub mod show;
pub mod sync;

use anyhow::{Context, Result};
use std::path::PathBuf;
use ticketry_core::{Config, Database, Ticket};

/// Fetch a ticket by ID, automatically importing it from another branch if it
/// is absent from the current branch. Prints a message when an import occurs.
pub fn get_ticket_or_import(
    db: &Database,
    repo_root: &std::path::Path,
    id: &str,
    branch: &str,
) -> Result<Ticket> {
    match db.get_ticket(id, branch) {
        Ok(t) => Ok(t),
        Err(ticketry_core::Error::NotFound(_)) => {
            let path = ticketry_core::import_ticket_from_branch(db, repo_root, id, branch)
                .map_err(|e| anyhow::anyhow!("Ticket '{id}' not found on branch '{branch}' and could not be imported: {e}"))?;
            eprintln!("Imported '{id}' from another branch.");
            let ticket = ticketry_core::parser::parse_ticket_file(&path, branch)?;
            db.upsert_ticket(&ticket)?;
            Ok(ticket)
        }
        Err(e) => Err(e.into()),
    }
}

/// Locate the repo root and open (or create) the ticketry database.
/// The database always lives in the main worktree root so all linked
/// worktrees share one index.
pub fn open_db() -> Result<(PathBuf, Config, Database, String)> {
    let repo_root = ticketry_core::git::find_repo_root(&std::env::current_dir()?)?;
    let main_root = ticketry_core::git::find_main_repo_root(&repo_root)?;
    let config = Config::load(&repo_root)
        .with_context(|| format!("Loading config from {}", repo_root.display()))?;
    let db_path = main_root.join(".ticketry").join("index.db");
    let db = Database::open(&db_path)?;
    let branch = ticketry_core::git::current_branch(&repo_root)?;
    let _ = ticketry_core::reindex_branch(&db, &repo_root, &branch);
    Ok((repo_root, config, db, branch))
}
