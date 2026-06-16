//! Detects and normalizes ticket references in markdown files.
//!
//! Two operations:
//! 1. **Convert bare references to links** — finds bare slug/UUID mentions in
//!    markdown bodies and converts them to `[slug](relative/path)` links that
//!    render correctly on GitHub.
//! 2. **Fix stale links** — when a ticket file is moved/renamed, updates any
//!    markdown links pointing to the old path.

use std::collections::HashMap;

mod index;
mod normalize;
mod scan;

#[cfg(test)]
mod tests;

pub use normalize::{normalize_file, NormalizeResult};
pub use scan::{normalize_all_files, scan_markdown_files};

/// Maps ticket slugs and UUIDs to their file paths (relative to repo root).
#[derive(Debug, Clone, Default)]
pub struct TicketIndex {
    /// slug → relative file path (e.g. "task-42" → "work/task-42.task.md")
    pub slug_to_path: HashMap<String, String>,
    /// UUID → relative file path
    pub id_to_path: HashMap<String, String>,
}
