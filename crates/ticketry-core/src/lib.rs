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
pub fn reindex_branch(
    db: &Database,
    repo_root: &std::path::Path,
    branch: &str,
) -> Result<usize> {
    db.clear_branch(branch)?;
    let paths = parser::scan_repo(repo_root)?;
    let mut count = 0;
    for path in paths {
        if let Ok(ticket) = parser::parse_ticket_file(&path, branch) {
            db.upsert_ticket(&ticket)?;
            count += 1;
        }
    }
    Ok(count)
}
