pub mod config;
pub mod db;
pub mod error;
pub mod git;
pub mod log;
pub mod parser;
pub mod ticket;

pub use config::Config;
pub use db::{Database, TicketFilter};
pub use error::{Error, Result};
pub use ticket::{Frontmatter, Priority, Ticket};

/// Re-index all `*.task.md` / `*.milestone.md` files in `repo_root` for `branch`.
///
/// The operation is atomic: if it fails partway through (e.g. DB locked by another
/// process) the pre-call DB state is restored via a SQLite SAVEPOINT rollback.
pub fn reindex_branch(db: &Database, repo_root: &std::path::Path, branch: &str) -> Result<usize> {
    db.reindex_branch(repo_root, branch)
}
