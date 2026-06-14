//! Health checks that run on every CLI invocation and surface warnings through
//! the MCP server. Health checks are **never** auto-fixed — they only report.
//! Use `ticketry fix` to apply fixes interactively.

use git2;
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;

use crate::{Database, Result};

/// Severity of a health issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// A single health issue detected by a check.
#[derive(Debug, Clone, Serialize)]
pub struct HealthIssue {
    pub severity: Severity,
    /// Machine-readable code (e.g. "DB_TRACKED_IN_GIT").
    pub code: &'static str,
    /// Short human-readable title.
    pub title: String,
    /// Longer explanation and suggested fix.
    pub detail: String,
    /// Whether `ticketry fix` can resolve this automatically.
    pub fixable: bool,
}

impl HealthIssue {
    fn error(
        code: &'static str,
        title: impl Into<String>,
        detail: impl Into<String>,
        fixable: bool,
    ) -> Self {
        Self {
            severity: Severity::Error,
            code,
            title: title.into(),
            detail: detail.into(),
            fixable,
        }
    }
    fn warn(
        code: &'static str,
        title: impl Into<String>,
        detail: impl Into<String>,
        fixable: bool,
    ) -> Self {
        Self {
            severity: Severity::Warning,
            code,
            title: title.into(),
            detail: detail.into(),
            fixable,
        }
    }
    #[allow(dead_code)]
    fn info(
        code: &'static str,
        title: impl Into<String>,
        detail: impl Into<String>,
        fixable: bool,
    ) -> Self {
        Self {
            severity: Severity::Info,
            code,
            title: title.into(),
            detail: detail.into(),
            fixable,
        }
    }
}

/// Run all health checks and return any issues found.
pub fn run_checks(db: &Database, repo_root: &Path, branch: &str) -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    check_db_not_tracked(&mut issues, repo_root);
    check_gitignore(&mut issues, repo_root);
    check_stale_fetch(&mut issues, repo_root);
    check_status_conflicts(&mut issues, db, branch);
    check_depends_on_slugs(&mut issues, db, branch);
    check_reserved_extra_fields(&mut issues, db, branch);
    check_bare_ticket_refs(&mut issues, db, repo_root, branch);
    check_stale_ticket_links(&mut issues, db, repo_root, branch);
    issues
}

// ── Individual checks ────────────────────────────────────────────────────────

/// Check that `.ticketry/index.db` is not tracked by git.
fn check_db_not_tracked(issues: &mut Vec<HealthIssue>, repo_root: &Path) {
    let db_path = repo_root.join(".ticketry").join("index.db");
    // Quick check: does git ls-files know about this path?
    let output = std::process::Command::new("git")
        .args(["ls-files", "--error-unmatch"])
        .arg(&db_path)
        .current_dir(repo_root)
        .output();

    let tracked = match output {
        Ok(o) => o.status.success(),
        Err(_) => return, // git not available — skip
    };

    if tracked {
        issues.push(HealthIssue::error(
            "DB_TRACKED_IN_GIT",
            ".ticketry/index.db is tracked by git",
            "The SQLite index database should never be committed. \
             It is a local cache rebuilt from ticket files. \
             Run `ticketry fix` to untrack it.",
            true,
        ));
    }
}

/// Check that `/.ticketry/index.db` appears in `.gitignore`.
fn check_gitignore(issues: &mut Vec<HealthIssue>, repo_root: &Path) {
    let gi_path = repo_root.join(".gitignore");
    let content = match std::fs::read_to_string(&gi_path) {
        Ok(c) => c,
        Err(_) => {
            issues.push(HealthIssue::warn(
                "NO_GITIGNORE",
                "No .gitignore found",
                "Create a .gitignore and add /.ticketry/index.db to prevent the \
                 index database from being accidentally committed. \
                 Run `ticketry fix` to create one.",
                true,
            ));
            return;
        }
    };

    let has_valid_entry = content.lines().any(|l| l.trim() == "/.ticketry/index.db");

    if !has_valid_entry {
        issues.push(HealthIssue::warn(
            "GITIGNORE_MISSING_ENTRY",
            ".gitignore is missing /.ticketry/index.db",
            "Add '/.ticketry/index.db' to .gitignore so the index database \
             is not accidentally committed. Run `ticketry fix` to add it.",
            true,
        ));
    }
}

/// Duration after which the last fetch/pull is considered stale.
const STALE_FETCH_HOURS: u64 = 6;

/// Check whether `git fetch` (or `git pull`) hasn't been run recently.
/// A stale FETCH_HEAD means the local view of remote branches may be out of
/// date, which can cause false STATUS_CONFLICT warnings and missed updates.
fn check_stale_fetch(issues: &mut Vec<HealthIssue>, repo_root: &Path) {
    let fetch_head = repo_root.join(".git").join("FETCH_HEAD");
    let mtime = match std::fs::metadata(&fetch_head) {
        Ok(meta) => match meta.modified() {
            Ok(t) => t,
            Err(_) => return,
        },
        Err(_) => return, // no FETCH_HEAD yet (fresh clone, never fetched)
    };

    let elapsed = match std::time::SystemTime::now().duration_since(mtime) {
        Ok(d) => d,
        Err(_) => return, // clock skew
    };

    let hours = elapsed.as_secs() / 3600;
    if hours < STALE_FETCH_HOURS {
        return;
    }

    let detail = if hours >= 24 {
        format!(
            "The last git fetch was {} days ago. Run `git fetch --all` to update \
             your local view of remote branches. Stale branch data can cause \
             false STATUS_CONFLICT warnings and hide recent ticket changes.",
            hours / 24
        )
    } else {
        format!(
            "The last git fetch was {} hours ago (threshold: {}h). Run `git fetch --all` \
             to update your local view of remote branches.",
            hours, STALE_FETCH_HOURS
        )
    };

    issues.push(HealthIssue::warn(
        "STALE_FETCH",
        format!("Last git fetch was {} hours ago", hours),
        detail,
        false, // not auto-fixable — requires network
    ));
}

/// Check for tickets whose status differs across branches (planning conflict).
fn check_status_conflicts(issues: &mut Vec<HealthIssue>, db: &Database, current_branch: &str) {
    let divergent = match db.find_divergent_ticket_ids() {
        Ok(d) => d,
        Err(_) => return,
    };

    if divergent.is_empty() {
        return;
    }

    // Group by ticket ID and build a report.
    let mut conflict_report = String::new();
    let mut seen: HashSet<String> = HashSet::new();

    for id in &divergent {
        if !seen.insert(id.clone()) {
            continue;
        }
        if let Ok(states) = db.get_ticket_branch_states(id) {
            let current_status = states
                .iter()
                .find(|(b, _)| b == current_branch)
                .map(|(_, s)| s.as_str())
                .unwrap_or("(absent)");

            let other_states: Vec<String> = states
                .iter()
                .filter(|(b, _)| b != current_branch)
                .map(|(b, s)| format!("{b}: {s}"))
                .collect();

            if !other_states.is_empty() {
                conflict_report.push_str(&format!(
                    "  {id}: this branch = {current_status}, others = [{}]\n",
                    other_states.join(", ")
                ));
            }
        }
    }

    if !conflict_report.is_empty() {
        issues.push(HealthIssue::warn(
            "STATUS_CONFLICT",
            format!(
                "{} ticket(s) have conflicting statuses across branches",
                divergent.len()
            ),
            format!(
                "The same ticket has different statuses on different branches. \
                 This usually means two people are planning the same work \
                 independently (one implementing, one cancelling/reprioritizing). \
                 Resolve by syncing branches and choosing the correct status.\n\n{}",
                conflict_report.trim_end()
            ),
            false, // not auto-fixable — requires human decision
        ));
    }
}

/// Check for depends_on entries that use slugs instead of UUIDs.
fn check_depends_on_slugs(issues: &mut Vec<HealthIssue>, db: &Database, branch: &str) {
    let slug_entries = match db.find_slug_depends_on(branch) {
        Ok(entries) => entries,
        Err(_) => return,
    };

    if slug_entries.is_empty() {
        return;
    }

    let mut report = String::new();
    for (ticket_id, dep_slug) in &slug_entries {
        report.push_str(&format!(
            "  {} depends on '{}' (slug, should be UUID)\n",
            ticket_id, dep_slug
        ));
    }

    issues.push(HealthIssue::warn(
        "DEPENDS_ON_SLUGS",
        format!(
            "{} depends_on reference(s) use slugs instead of UUIDs",
            slug_entries.len()
        ),
        format!(
            "Some tickets reference dependencies by slug instead of UUID. \
             Slugs can collide across branches; UUIDs are canonical. \
             Run `ticketry fix` to normalize them.\n\n{}",
            report.trim_end()
        ),
        true,
    ));
}

/// YAML frontmatter field names that are inferred by ticketry (e.g. branch
/// comes from git, author from commit history). Putting these in YAML is
/// misleading since the value will be ignored in favor of the inferred one.
const RESERVED_EXTRA_FIELDS: &[&str] = &["branch", "author"];

/// Warn when tickets have YAML frontmatter fields whose names collide with
/// values that ticketry infers from context (git branch, commit author, etc.).
/// These fields end up in `extra` but are never used — ticketry always uses
/// the inferred value instead.
fn check_reserved_extra_fields(issues: &mut Vec<HealthIssue>, db: &Database, branch: &str) {
    let tickets = match db.query_tickets(&crate::TicketFilter {
        branch: Some(branch.to_string()),
        ..Default::default()
    }) {
        Ok(t) => t,
        Err(_) => return,
    };

    let mut violations: Vec<(String, String)> = Vec::new();
    for t in &tickets {
        for field in RESERVED_EXTRA_FIELDS {
            if t.extra.contains_key(*field) {
                violations.push((t.slug.clone(), field.to_string()));
            }
        }
    }

    if violations.is_empty() {
        return;
    }

    let mut report = String::new();
    for (slug, field) in &violations {
        report.push_str(&format!(
            "  {slug}: '{field}' is inferred, remove from YAML\n"
        ));
    }

    issues.push(HealthIssue::warn(
        "RESERVED_EXTRA_FIELD",
        format!("{} ticket(s) have reserved field names in YAML frontmatter", violations.len()),
        format!(
            "These field names are inferred by ticketry from context and should not \
             appear in YAML frontmatter. The YAML value is ignored.\n\n{}\n             Remove these fields manually from the ticket files.",
            report.trim_end()
        ),
        false, // not auto-fixable — user must decide to remove
    ));
}

/// Check for bare ticket references (slugs/UUIDs) in markdown files that
/// should be converted to clickable markdown links.
fn check_bare_ticket_refs(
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
fn check_stale_ticket_links(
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

// ── Fixes ────────────────────────────────────────────────────────────────────

/// Run auto-fixes for all fixable issues found by health checks.
/// Returns a summary of what was fixed.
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
