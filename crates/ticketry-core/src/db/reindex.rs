use std::path::{Path, PathBuf};

use tracing::{info, warn};
use uuid::Uuid;

use crate::error::Result;
use crate::parser;

use super::Database;

impl Database {
    /// Re-index all `*.task.md` / `*.milestone.md` files in `repo_root` for `branch`.
    ///
    /// The entire operation runs inside a SQLite SAVEPOINT so that a partial failure
    /// (e.g. "database is locked" mid-insert) rolls back to the pre-call state instead
    /// of leaving the DB empty after `clear_branch` succeeded.
    pub fn reindex_branch(&self, repo_root: &Path, branch: &str) -> Result<usize> {
        self.conn.execute_batch("SAVEPOINT reindex")?;
        let result = self.do_reindex(repo_root, branch);
        if result.is_ok() {
            let _ = self.conn.execute_batch("RELEASE SAVEPOINT reindex");
        } else {
            let _ = self.conn.execute_batch("ROLLBACK TO SAVEPOINT reindex");
        }
        result
    }

    fn do_reindex(&self, repo_root: &Path, branch: &str) -> Result<usize> {
        self.clear_branch(branch)?;

        // Pre-pass: upgrade tickets with slug-based IDs to UUID format.
        // Agents sometimes create tickets manually without ticketry CLI/MCP.
        let paths = parser::scan_repo(repo_root)?;
        for path in &paths {
            if upgrade_slug_id_to_uuid(path)? {
                info!("upgraded slug-id ticket to UUID: {}", path.display());
            }
        }

        // Pass 1: upsert all tickets so the dependency graph is complete.
        let mut count = 0;
        let mut skipped = 0;
        let mut ticket_paths: Vec<PathBuf> = Vec::new();
        for path in &paths {
            match parser::parse_ticket_file(path, branch) {
                Ok(ticket) => {
                    self.upsert_ticket(&ticket)?;
                    count += 1;
                    ticket_paths.push(path.clone());
                }
                Err(e) => {
                    // Surface unparseable files instead of dropping them silently.
                    skipped += 1;
                    warn!("skipped unparseable file {}: {}", path.display(), e);
                }
            }
        }
        if skipped > 0 {
            warn!("skipped {skipped} unparseable files");
        }
        // Pass 2: normalize depends_on slugs → UUIDs now that all tickets
        // are indexed and slug collisions are fully known.
        for path in &ticket_paths {
            if self.normalize_depends_on_in_frontmatter(branch, path)? {
                // Re-parse and re-upsert so that ticket_dependencies
                // reflects the normalized UUIDs, not the old slugs.
                if let Ok(ticket) = parser::parse_ticket_file(path, branch) {
                    self.upsert_ticket(&ticket)?;
                }
            }
        }
        Ok(count)
    }
}

/// Heuristic: does this string look like a UUID?
/// UUIDs have the pattern 8-4-4-4-12 hex digits, e.g.
/// `550e8400-e29b-41d4-a716-446655440000`.
pub fn looks_like_uuid(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() != 36 {
        return false;
    }
    // Check dash positions.
    for &pos in &[8, 13, 18, 23] {
        if chars[pos] != '-' {
            return false;
        }
    }
    // All other chars must be hex digits.
    for (i, &c) in chars.iter().enumerate() {
        if i == 8 || i == 13 || i == 18 || i == 23 {
            continue;
        }
        if !c.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

/// Rewrite a ticket file if its `id` is a human-readable slug (not a UUID),
/// assigning a random UUID and preserving the old id value as the `slug` field.
/// Returns `true` if the file was modified.
///
/// This handles tickets created manually (e.g. by agents without ticketry CLI)
/// so that `depends_on` references can be normalized to UUIDs.
pub fn upgrade_slug_id_to_uuid(path: &Path) -> Result<bool> {
    let content = std::fs::read_to_string(path)?;
    let (mut fm, description) = parser::split_frontmatter(&content)?;

    if looks_like_uuid(&fm.id) {
        return Ok(false);
    }

    let old_id = fm.id.clone();
    fm.id = Uuid::new_v4().to_string();
    fm.slug = old_id;
    parser::canonicalize_frontmatter_for_write(&mut fm);

    let yaml = serde_yaml::to_string(&fm)?;
    let new_content = if description.is_empty() {
        format!("---\n{yaml}---\n")
    } else {
        format!("---\n{yaml}---\n\n{description}")
    };
    std::fs::write(path, new_content)?;
    Ok(true)
}
