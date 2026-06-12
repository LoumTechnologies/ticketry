pub mod config;
pub mod db;
pub mod error;
pub mod git;
pub mod health;
pub mod log;
pub mod parser;
pub mod ticket;

pub use config::Config;
pub use db::{Database, FieldFilter, FilterOp, SlugDisplay, SortSpec, TicketFilter};
pub use error::{Error, Result};
pub use git::{CommitInfo, CommitMatch};
pub use ticket::{Frontmatter, Priority, Ticket};

/// Import a ticket file from another branch into the current working tree,
/// stage it, and commit it. Returns the absolute path of the imported file.
///
/// Looks up all branches for `ticket_id`, picks the most-recently-updated
/// snapshot, copies its file into the working tree at the same relative path,
/// then runs `git add` + `git commit`.
pub fn import_ticket_from_branch(
    db: &Database,
    repo_root: &std::path::Path,
    ticket_id: &str,
    current_branch: &str,
) -> Result<std::path::PathBuf> {
    let ghost_tickets = db.get_tickets_not_on_branch(current_branch)?;
    let source = ghost_tickets
        .iter()
        .find(|t| t.id == ticket_id)
        .ok_or_else(|| Error::NotFound(format!("Ticket '{ticket_id}' not found on any branch")))?;

    let rel_path = source
        .path
        .strip_prefix(repo_root)
        .map_err(|_| Error::Git(git2::Error::from_str("ticket path is not within repo root")))?;
    let rel_str = rel_path
        .to_str()
        .ok_or_else(|| Error::Git(git2::Error::from_str("non-UTF-8 ticket path")))?;

    let content = git::read_file_from_branch(repo_root, &source.branch, rel_str)?.ok_or_else(
        || Error::NotFound(format!("File not found on branch '{}'", source.branch)),
    )?;

    let dest = repo_root.join(rel_path);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&dest, &content)?;

    git::stage_and_commit(
        repo_root,
        rel_str,
        &format!("Import {ticket_id} from '{}'", source.branch),
    )?;

    Ok(dest)
}

/// Re-index all `*.task.md` / `*.milestone.md` files in `repo_root` for `branch`.
///
/// The operation is atomic: if it fails partway through (e.g. DB locked by another
/// process) the pre-call DB state is restored via a SQLite SAVEPOINT rollback.
pub fn reindex_branch(db: &Database, repo_root: &std::path::Path, branch: &str) -> Result<usize> {
    db.reindex_branch(repo_root, branch)
}

/// Find git commits related to one or more tickets and their descendants.
///
/// Searches commit messages (case-insensitive) for each ticket's slug and UUID,
/// plus the slugs/UUIDs of all child tickets recursively. Returns commits
/// sorted by date descending (most recent first, as returned by git).
pub fn find_ticket_commits(
    db: &Database,
    repo_root: &std::path::Path,
    ticket_ids: &[&str],
    branch: &str,
    max_count: Option<usize>,
) -> Result<Vec<CommitMatch>> {
    let terms = collect_ticket_terms(db, ticket_ids, branch)?;
    git::find_commits_by_terms(repo_root, &terms, None, max_count)
}

/// Like `find_ticket_commits` but returns the full commit history with
/// match markers. Use this for graph-like display with gap ellipsis.
pub fn find_ticket_commits_with_gaps(
    db: &Database,
    repo_root: &std::path::Path,
    ticket_ids: &[&str],
    branch: &str,
    max_count: Option<usize>,
) -> Result<Vec<(CommitInfo, bool)>> {
    let terms = collect_ticket_terms(db, ticket_ids, branch)?;
    git::find_commits_with_gaps(repo_root, &terms, max_count)
}

/// Collect all search terms (slug + UUID) for multiple tickets and their descendants.
fn collect_ticket_terms(db: &Database, ticket_ids: &[&str], branch: &str) -> Result<Vec<String>> {
    let mut terms = Vec::new();
    for ticket_id in ticket_ids {
        let ticket = db.get_ticket(ticket_id, branch)?;
        let descendant_ids = db.get_descendant_ids(ticket_id, branch)?;

        terms.push(ticket.slug.clone());
        terms.push(ticket.id.clone());
        for id in &descendant_ids {
            if let Ok(t) = db.get_ticket(id, branch) {
                terms.push(t.slug);
                terms.push(t.id);
            }
        }
    }
    terms.sort();
    terms.dedup();
    Ok(terms)
}
