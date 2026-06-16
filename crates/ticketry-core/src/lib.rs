pub mod agents;
pub mod config;
pub mod db;
pub mod error;
pub mod git;
pub mod health;
pub mod log;
pub mod markdown;
pub mod milestone_migration;
pub mod parser;
pub mod reference;
pub mod templates;
pub mod thread;
pub mod ticket;
pub mod ticket_path;
pub mod transclusion;
pub mod validation;
pub mod workflow;

pub use agents::render_agents_section;
pub use config::{
    BodyRule, BodyRuleType, Config, FieldConfig, FieldType, RelationConfig, RelationDirection,
    TicketTypeConfig,
};
pub use db::{Database, FieldFilter, FilterOp, SlugDisplay, SortSpec, TicketFilter};
pub use error::{Error, Result};
pub use git::{CommitInfo, CommitMatch};
pub use markdown::body_rule_violations;
pub use milestone_migration::{find_legacy_files, migrate_all, migrate_file};
pub use reference::{NormalizeResult, TicketIndex};
pub use thread::{
    build_thread_lines, build_thread_view, caller_is_assignee, list_thread_authors,
    resolve_agent_identity, thread_history, word_level_blame, LineAnnotation, TextSpan, ThreadLine,
    ThreadSnapshot, Utterance,
};
pub use ticket::{Frontmatter, Priority, Ticket};
pub use ticket_path::{absolute, relative, relative_utf8};
pub use transclusion::resolve_transclusions;
pub use validation::{
    find_type_config, validate_ticket_fields, validate_ticket_fields_with_lookup, FieldViolation,
};

/// Import a ticket file from another branch into the current working tree,
/// stage it, and commit it. Returns the absolute path of the imported file.
///
/// Looks up all branches for `ticket_id`, picks the most-recently-updated
/// snapshot, copies its file into the working tree at the same relative path,
/// then runs `git add` + `git commit` with a message that includes the ticket
/// slug per the project commit convention (see AGENTS.md).
pub fn import_ticket_from_branch(
    db: &Database,
    repo_root: &std::path::Path,
    ticket_id: &str,
    current_branch: &str,
) -> Result<std::path::PathBuf> {
    let ghost_tickets = db.get_tickets_not_on_branch(current_branch)?;
    let source = ghost_tickets
        .iter()
        .find(|t| t.id == ticket_id || t.slug == ticket_id)
        .ok_or_else(|| Error::NotFound(format!("Ticket '{ticket_id}' not found on any branch")))?;

    let rel_path = source
        .path
        .strip_prefix(repo_root)
        .map_err(|_| Error::Git(git2::Error::from_str("ticket path is not within repo root")))?;
    let rel_str = rel_path
        .to_str()
        .ok_or_else(|| Error::Git(git2::Error::from_str("non-UTF-8 ticket path")))?;

    let content = git::read_file_from_branch(repo_root, &source.branch, rel_str)?
        .ok_or_else(|| Error::NotFound(format!("File not found on branch '{}'", source.branch)))?;

    let dest = repo_root.join(rel_path);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&dest, &content)?;

    let slug = &source.slug;
    git::stage_and_commit(
        repo_root,
        rel_str,
        &format!("{slug}: import from '{}' ({ticket_id})", source.branch),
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
    let (terms, _file_paths) = collect_ticket_search_data(db, ticket_ids, branch, repo_root)?;
    git::find_commits_by_terms(repo_root, &terms, None, max_count)
}

/// Like `find_ticket_commits` but returns the full commit history with
/// match markers. Also includes commits that modified the ticket files
/// themselves (even without slug/UUID in the message). Use this for
/// graph-like display with gap ellipsis.
pub fn find_ticket_commits_with_gaps(
    db: &Database,
    repo_root: &std::path::Path,
    ticket_ids: &[&str],
    branch: &str,
    max_count: Option<usize>,
) -> Result<Vec<(CommitInfo, bool)>> {
    let (terms, file_paths) = collect_ticket_search_data(db, ticket_ids, branch, repo_root)?;
    git::find_commits_with_gaps(repo_root, &terms, &file_paths, max_count)
}

/// Collect search terms and relative file paths for multiple tickets and descendants.
fn collect_ticket_search_data(
    db: &Database,
    ticket_ids: &[&str],
    branch: &str,
    repo_root: &std::path::Path,
) -> Result<(Vec<String>, Vec<String>)> {
    let mut terms = Vec::new();
    let mut file_paths = Vec::new();
    for ticket_id in ticket_ids {
        let ticket = db.get_ticket(ticket_id, branch)?;
        let descendant_ids = db.get_descendant_ids(ticket_id, branch)?;

        terms.push(ticket.slug.clone());
        terms.push(ticket.id.clone());
        if let Ok(rel) = ticket.path.strip_prefix(repo_root) {
            if let Some(s) = rel.to_str() {
                file_paths.push(s.to_string());
            }
        }
        for id in &descendant_ids {
            if let Ok(t) = db.get_ticket(id, branch) {
                terms.push(t.slug);
                terms.push(t.id);
                if let Ok(rel) = t.path.strip_prefix(repo_root) {
                    if let Some(s) = rel.to_str() {
                        file_paths.push(s.to_string());
                    }
                }
            }
        }
    }
    terms.sort();
    terms.dedup();
    file_paths.sort();
    file_paths.dedup();
    Ok((terms, file_paths))
}
