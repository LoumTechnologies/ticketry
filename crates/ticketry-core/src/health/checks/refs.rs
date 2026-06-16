use std::path::Path;

use crate::Database;

use super::super::HealthIssue;

/// Check for bare ticket references (slugs/UUIDs) in markdown files that
/// should be converted to clickable markdown links.
pub(crate) fn check_bare_ticket_refs(
    issues: &mut Vec<HealthIssue>,
    db: &Database,
    repo_root: &Path,
    branch: &str,
) {
    let index = match crate::reference::TicketIndex::from_db(db, repo_root, branch) {
        Ok(i) => i,
        Err(_) => return,
    };

    if index.slug_to_path.is_empty() && index.id_to_path.is_empty() {
        return;
    }

    let mut total_bare = 0usize;
    let mut affected_files: Vec<String> = Vec::new();

    let md_files = match crate::reference::scan_markdown_files(repo_root) {
        Ok(f) => f,
        Err(_) => return,
    };

    for abs_path in &md_files {
        let rel_path = match abs_path.strip_prefix(repo_root) {
            Ok(p) => p,
            Err(_) => continue,
        };
        let content = match std::fs::read_to_string(abs_path) {
            Ok(c) => c,
            Err(_) => continue,
        };
        let result = crate::reference::normalize_file(&content, &index, rel_path);
        if result.bare_refs_fixed > 0 {
            total_bare += result.bare_refs_fixed;
            affected_files.push(rel_path.to_string_lossy().to_string());
        }
    }

    if total_bare == 0 {
        return;
    }

    let mut detail = format!(
        "Found {total_bare} bare ticket reference(s) in {} markdown file(s).\n\n",
        affected_files.len()
    );
    for f in &affected_files {
        detail.push_str(&format!("  {f}\n"));
    }
    detail.push_str("\nRun `ticketry fix` to convert bare references to markdown links.");

    issues.push(HealthIssue::warn(
        "BARE_TICKET_REFS",
        format!(
            "{total_bare} bare ticket reference(s) in {} file(s)",
            affected_files.len()
        ),
        detail,
        true,
    ));
}

/// Check for stale markdown links where the target ticket file has been
/// moved or renamed.
pub(crate) fn check_stale_ticket_links(
    issues: &mut Vec<HealthIssue>,
    db: &Database,
    repo_root: &Path,
    branch: &str,
) {
    let index = match crate::reference::TicketIndex::from_db(db, repo_root, branch) {
        Ok(i) => i,
        Err(_) => return,
    };

    if index.slug_to_path.is_empty() && index.id_to_path.is_empty() {
        return;
    }

    let mut total_stale = 0usize;
    let mut affected_files: Vec<String> = Vec::new();

    let md_files = match crate::reference::scan_markdown_files(repo_root) {
        Ok(f) => f,
        Err(_) => return,
    };

    for abs_path in &md_files {
        let rel_path = match abs_path.strip_prefix(repo_root) {
            Ok(p) => p,
            Err(_) => continue,
        };
        let content = match std::fs::read_to_string(abs_path) {
            Ok(c) => c,
            Err(_) => continue,
        };
        let result = crate::reference::normalize_file(&content, &index, rel_path);
        if result.stale_links_fixed > 0 {
            total_stale += result.stale_links_fixed;
            affected_files.push(rel_path.to_string_lossy().to_string());
        }
    }

    if total_stale == 0 {
        return;
    }

    let mut detail = format!(
        "Found {total_stale} stale ticket link(s) in {} markdown file(s).\n\n",
        affected_files.len()
    );
    for f in &affected_files {
        detail.push_str(&format!("  {f}\n"));
    }
    detail.push_str("\nRun `ticketry fix` to update stale links to the correct paths.");

    issues.push(HealthIssue::warn(
        "STALE_TICKET_LINKS",
        format!(
            "{total_stale} stale ticket link(s) in {} file(s)",
            affected_files.len()
        ),
        detail,
        true,
    ));
}
