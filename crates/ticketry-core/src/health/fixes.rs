use std::path::Path;

use crate::{Database, Result};

use super::run_checks;

pub fn run_fixes(db: &Database, repo_root: &Path, branch: &str) -> Result<Vec<String>> {
    let issues = run_checks(db, repo_root, branch);
    let mut fixed = Vec::new();

    for issue in &issues {
        if !issue.fixable {
            continue;
        }
        match issue.code {
            "DB_TRACKED_IN_GIT" => {
                if fix_db_not_tracked(repo_root).is_ok() {
                    fixed.push("Untracked .ticketry/index.db from git".to_string());
                }
            }
            "NO_GITIGNORE" | "GITIGNORE_MISSING_ENTRY" => {
                if fix_gitignore(repo_root).is_ok() {
                    fixed.push("Added /.ticketry/index.db to .gitignore".to_string());
                }
            }
            "DEPENDS_ON_SLUGS" => {
                if let Ok(count) = fix_depends_on_slugs(db, repo_root, branch) {
                    fixed.push(format!(
                        "Normalized {} depends_on reference(s) from slugs to UUIDs",
                        count
                    ));
                }
            }
            "BARE_TICKET_REFS" | "STALE_TICKET_LINKS" => {
                if let Ok((files, bare, stale)) = fix_ticket_refs(db, repo_root, branch) {
                    let mut parts: Vec<String> = Vec::new();
                    if bare > 0 {
                        parts.push(format!("{bare} bare reference(s) converted to links"));
                    }
                    if stale > 0 {
                        parts.push(format!("{stale} stale link(s) updated"));
                    }
                    if !parts.is_empty() {
                        fixed.push(format!(
                            "Fixed ticket references in {} file(s): {}",
                            files,
                            parts.join(", ")
                        ));
                    }
                }
            }
            "MILESTONE_MIGRATION" => {
                if let Ok(count) = crate::milestone_migration::migrate_all(db, repo_root, branch) {
                    if count > 0 {
                        fixed.push(format!(
                            "Migrated {count} ticket file(s) to milestone type + relations format"
                        ));
                    }
                }
            }
            _ => {}
        }
    }

    Ok(fixed)
}

fn fix_db_not_tracked(repo_root: &Path) -> Result<()> {
    let output = std::process::Command::new("git")
        .args(["rm", "--cached", "-r", "-q", ".ticketry/"])
        .current_dir(repo_root)
        .output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(crate::Error::Git(git2::Error::from_str(&format!(
            "git rm --cached failed: {stderr}"
        ))));
    }
    Ok(())
}

fn fix_gitignore(repo_root: &Path) -> Result<()> {
    use std::io::Write;
    let gi_path = repo_root.join(".gitignore");
    let new_entry = "/.ticketry/index.db";

    if gi_path.exists() {
        let existing = std::fs::read_to_string(&gi_path)?;

        // Check if old broad entry exists and replace it
        let lines: Vec<&str> = existing.lines().collect();
        let has_old_entry = lines.iter().any(|l| {
            let trimmed = l.trim();
            trimmed == "/.ticketry/" || trimmed == ".ticketry/"
        });

        if has_old_entry {
            // Remove old entries and write new entry
            let filtered_lines: Vec<&str> = lines
                .into_iter()
                .filter(|l| {
                    let trimmed = l.trim();
                    trimmed != "/.ticketry/" && trimmed != ".ticketry/"
                })
                .collect();

            let mut content = filtered_lines.join("\n");
            if !content.is_empty() && !content.ends_with('\n') {
                content.push('\n');
            }
            if !content.is_empty() {
                content.push_str(new_entry);
                content.push('\n');
            } else {
                content = format!("{}\n", new_entry);
            }
            std::fs::write(&gi_path, content)?;
        } else {
            // Append new entry if not already present
            let has_new_entry = lines.iter().any(|l| l.trim() == new_entry);
            if !has_new_entry {
                let mut f = std::fs::OpenOptions::new().append(true).open(&gi_path)?;
                if !existing.ends_with('\n') {
                    f.write_all(b"\n")?;
                }
                f.write_all(format!("{}\n", new_entry).as_bytes())?;
            }
        }
    } else {
        std::fs::write(&gi_path, format!("{}\n", new_entry))?;
    }
    Ok(())
}

/// Normalize depends_on entries from slugs to UUIDs across all ticket files
/// on a branch. First upgrades any tickets with slug-based IDs to UUID format
/// (handling tickets created manually without ticketry CLI/MCP), then resolves
/// slug-based `depends_on` references to UUIDs. Returns the number of files modified.
fn fix_depends_on_slugs(db: &Database, repo_root: &Path, branch: &str) -> Result<usize> {
    let paths = crate::parser::scan_repo(repo_root)?;
    let mut count = 0;

    // Pass 1: upgrade tickets with slug-based IDs to UUID format.
    for path in &paths {
        if crate::db::upgrade_slug_id_to_uuid(path)? {
            // Re-parse and re-upsert so the DB has the new UUID ID
            // (needed for resolve_dependency_ids in Pass 2).
            if let Ok(ticket) = crate::parser::parse_ticket_file(path, branch) {
                db.upsert_ticket(&ticket)?;
            }
            count += 1;
        }
    }

    // Pass 2: normalize depends_on slugs → UUIDs now that all tickets
    // have proper UUID IDs.
    for path in &paths {
        if db.normalize_depends_on_in_frontmatter(branch, path)? {
            if let Ok(ticket) = crate::parser::parse_ticket_file(path, branch) {
                db.upsert_ticket(&ticket)?;
            }
            count += 1;
        }
    }

    Ok(count)
}

/// Normalize ticket references in all markdown files: convert bare slug/UUID
/// references to markdown links and update stale links to moved tickets.
/// Returns (files_modified, bare_refs_fixed, stale_links_fixed).
fn fix_ticket_refs(db: &Database, repo_root: &Path, branch: &str) -> Result<(usize, usize, usize)> {
    let index = crate::reference::TicketIndex::from_db(db, repo_root, branch)?;
    crate::reference::normalize_all_files(repo_root, &index)
}
