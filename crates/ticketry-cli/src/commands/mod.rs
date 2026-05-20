pub mod delete;
pub mod edit;
pub mod index;
pub mod init;
pub mod list;
pub mod milestone;
pub mod move_;
pub mod new;
pub mod show;
pub mod sync;

use anyhow::{Context, Result};
use std::path::PathBuf;
use ticketry_core::{Config, Database};

/// Locate the repo root and open (or create) the ticketry database.
pub fn open_db() -> Result<(PathBuf, Config, Database, String)> {
    let repo_root = ticketry_core::git::find_repo_root(&std::env::current_dir()?)?;
    let work_dir = repo_root.join("work");
    let config = Config::load(&work_dir)
        .with_context(|| format!("Loading config from {}", work_dir.display()))?;
    let db_path = repo_root.join(".ticketry").join("index.db");
    let db = Database::open(&db_path)?;
    let branch = ticketry_core::git::current_branch(&repo_root)?;
    Ok((repo_root, config, db, branch))
}
