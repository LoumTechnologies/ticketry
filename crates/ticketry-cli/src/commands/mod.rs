pub mod ac;
pub mod agents;
pub mod archive;
pub mod autoindex;
pub mod automations;
pub mod board;
pub mod commits;
pub mod completions;
pub mod decision;
pub mod delete;
pub mod doc;
pub mod edit;
pub mod field;
pub mod fix;
pub mod init;
pub mod list;
pub mod mcp_setup;
pub mod migrate;
pub mod milestone;
pub mod move_;
pub mod new;
pub mod note;
pub mod plan;
pub mod refs;
pub mod session_hook;
pub mod set;
pub mod show;
pub mod status;
pub mod sync;
pub mod thread;
pub mod update;
pub mod workflow_guard;

use anyhow::{Context, Result};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use ticketry_core::{Config, Database, Ticket};

/// Upstream repository, used to build release and install-script URLs.
pub const TICKETRY_REPO: &str = "LoumTechnologies/ticketry";

/// Set from `--quiet` / `TICKETRY_QUIET` in `main()`. Suppresses the
/// health-check warning footer printed by [`open_db`]. Real errors (anything
/// returned as `Err` from a command) are unaffected — they propagate through
/// `main`'s `Result` regardless of this flag, so silencing warnings never
/// hides a genuine failure.
static QUIET: AtomicBool = AtomicBool::new(false);

pub fn set_quiet(quiet: bool) {
    QUIET.store(quiet, Ordering::Relaxed);
}

/// Serialize a ticket to a JSON object for `--json` output, normalizing the
/// `path`/`full_path` fields to match the MCP shape: `path` is repo-relative,
/// `full_path` is the absolute filesystem path.
pub(crate) fn ticket_json(t: &Ticket, repo_root: &std::path::Path) -> serde_json::Value {
    let mut v = serde_json::to_value(t).unwrap_or(serde_json::Value::Null);
    if let Some(obj) = v.as_object_mut() {
        obj.insert(
            "path".to_string(),
            serde_json::Value::String(ticketry_core::relative(repo_root, &t.path)),
        );
        obj.insert(
            "full_path".to_string(),
            serde_json::Value::String(ticketry_core::absolute(&t.path)),
        );
    }
    v
}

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
///
/// Runs health checks after opening the DB and prints any errors/warnings
/// to stderr.
pub fn open_db() -> Result<(PathBuf, Config, Database, String)> {
    open_db_inner(true, true)
}

/// Like [`open_db`] but skips the health-check footer. Used by commands such
/// as `fix` that render the health issues themselves.
pub fn open_db_quiet() -> Result<(PathBuf, Config, Database, String)> {
    open_db_inner(false, true)
}

/// Like [`open_db_quiet`] but skips the branch reindex. Used by `fix --staged`
/// so the pre-commit hook reads staged git blobs directly without re-scanning
/// the worktree.
pub fn open_db_for_staged() -> Result<(PathBuf, Config, Database, String)> {
    open_db_inner(false, false)
}

fn open_db_inner(
    report_health: bool,
    reindex: bool,
) -> Result<(PathBuf, Config, Database, String)> {
    let repo_root = ticketry_core::git::find_repo_root(&std::env::current_dir()?)?;
    let main_root = ticketry_core::git::find_main_repo_root(&repo_root)?;
    let config = Config::load(&repo_root)
        .with_context(|| format!("Loading config from {}", repo_root.display()))?;
    let db_path = main_root.join(".ticketry").join("index.db");
    let db = Database::open(&db_path)?;
    let branch = ticketry_core::git::current_branch(&repo_root)?;
    let reindex_err = if reindex {
        ticketry_core::reindex_branch(&db, &repo_root, &branch).err()
    } else {
        None
    };

    if !report_health || QUIET.load(Ordering::Relaxed) {
        // Still warn about reindex failure even if health checks are suppressed.
        if let Some(e) = &reindex_err {
            warn_reindex_failed(e);
        }
        return Ok((repo_root, config, db, branch));
    }

    // Run health checks and report to stderr.
    let issues = ticketry_core::health::run_checks(&db, &repo_root, &branch);
    if !issues.is_empty() {
        let error_count = issues
            .iter()
            .filter(|i| i.severity == ticketry_core::health::Severity::Error)
            .count();
        let warn_count = issues
            .iter()
            .filter(|i| i.severity == ticketry_core::health::Severity::Warning)
            .count();
        let mut prefix = String::from("ticketry: ");
        if error_count > 0 {
            prefix.push_str(&format!("{error_count} error(s)"));
        }
        if warn_count > 0 {
            if error_count > 0 {
                prefix.push_str(", ");
            }
            prefix.push_str(&format!("{warn_count} warning(s)"));
        }
        eprintln!("{}", prefix);
        for issue in &issues {
            let icon = match issue.severity {
                ticketry_core::health::Severity::Error => "✖",
                ticketry_core::health::Severity::Warning => "⚠",
                ticketry_core::health::Severity::Info => "ℹ",
            };
            eprintln!(
                "  {icon} [{code}] {title}",
                code = issue.code,
                title = issue.title
            );
            if issue.fixable {
                eprintln!("    💡 Run `ticketry fix` to fix this.");
            }
        }
        eprintln!();
    }

    // Warn about reindex failure.
    if let Some(e) = &reindex_err {
        warn_reindex_failed(e);
    }

    Ok((repo_root, config, db, branch))
}

/// Print a warning to stderr when reindex fails, matching the MCP message format.
/// This ensures users are aware the DB may be stale.
fn warn_reindex_failed(err: &ticketry_core::Error) {
    eprintln!(
        "ticketry: REINDEX FAILED ({err}). The DB index may be stale. \
A write lock is likely held by another ticketry process (e.g. `ticketry ui`). \
Close it, then run `ticketry index` to rebuild the index."
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_warn_reindex_failed_formats_message() {
        let err = ticketry_core::Error::Io(std::io::Error::other("database is locked"));
        // Just verify that warn_reindex_failed runs without panicking
        // and emits to stderr (which is captured by the test harness).
        warn_reindex_failed(&err);
    }

    #[test]
    fn test_warn_reindex_failed_with_parse_error() {
        let err = ticketry_core::Error::Parse("malformed ticket data".to_string());
        warn_reindex_failed(&err);
    }
}
