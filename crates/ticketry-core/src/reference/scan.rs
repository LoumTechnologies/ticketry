use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

use super::normalize::normalize_file;
use super::TicketIndex;

/// Scan a repository for all markdown files (not just ticket files).
pub fn scan_markdown_files(repo_root: &Path) -> Result<Vec<PathBuf>> {
    let walk = ignore::WalkBuilder::new(repo_root)
        .hidden(false)
        .add_custom_ignore_filename(".ticketryignore")
        .build();

    let mut paths = vec![];
    for entry in walk {
        match entry {
            Ok(e) if e.file_type().map(|ft| ft.is_file()).unwrap_or(false) => {
                let path = e.into_path();
                let is_md = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case("md"))
                    .unwrap_or(false);
                if is_md {
                    paths.push(path);
                }
            }
            _ => {}
        }
    }
    Ok(paths)
}

/// Scan the repository for all markdown files and normalize references in each.
/// Returns (files_modified, bare_refs_fixed, stale_links_fixed).
pub fn normalize_all_files(repo_root: &Path, index: &TicketIndex) -> Result<(usize, usize, usize)> {
    let md_files = scan_markdown_files(repo_root)?;
    let mut files_modified = 0usize;
    let mut total_bare = 0usize;
    let mut total_stale = 0usize;

    for abs_path in &md_files {
        let rel_path = abs_path
            .strip_prefix(repo_root)
            .map_err(|_| Error::Parse("file outside repo root".into()))?;

        let content = std::fs::read_to_string(abs_path)?;
        let result = normalize_file(&content, index, rel_path);

        if result.is_modified() {
            std::fs::write(abs_path, &result.content)?;
            files_modified += 1;
            total_bare += result.bare_refs_fixed;
            total_stale += result.stale_links_fixed;
        }
    }

    Ok((files_modified, total_bare, total_stale))
}
