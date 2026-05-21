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

/// Re-index all ticket files in `work_dir` for `branch`, replacing any
/// previously stored data for that branch in the database.
pub fn reindex_branch(
    db: &Database,
    work_dir: &std::path::Path,
    branch: &str,
    config: &Config,
) -> Result<usize> {
    db.clear_branch(branch)?;
    let paths = parser::scan_work_dir(work_dir, config)?;
    let mut count = 0;
    for path in paths {
        if let Ok(ticket) = parser::parse_ticket_file(&path, work_dir, branch, config) {
            db.upsert_ticket(&ticket)?;
            count += 1;
        }
    }
    Ok(count)
}
