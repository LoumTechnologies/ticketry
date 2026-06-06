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
    fn error(code: &'static str, title: impl Into<String>, detail: impl Into<String>, fixable: bool) -> Self {
        Self { severity: Severity::Error, code, title: title.into(), detail: detail.into(), fixable }
    }
    fn warn(code: &'static str, title: impl Into<String>, detail: impl Into<String>, fixable: bool) -> Self {
        Self { severity: Severity::Warning, code, title: title.into(), detail: detail.into(), fixable }
    }
    #[allow(dead_code)]
    fn info(code: &'static str, title: impl Into<String>, detail: impl Into<String>, fixable: bool) -> Self {
        Self { severity: Severity::Info, code, title: title.into(), detail: detail.into(), fixable }
    }
}

/// Run all health checks and return any issues found.
pub fn run_checks(db: &Database, repo_root: &Path, branch: &str) -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    check_db_not_tracked(&mut issues, repo_root);
    check_gitignore(&mut issues, repo_root);
    check_status_conflicts(&mut issues, db, branch);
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

/// Check that `.ticketry/` appears in `.gitignore`.
fn check_gitignore(issues: &mut Vec<HealthIssue>, repo_root: &Path) {
    let gi_path = repo_root.join(".gitignore");
    let content = match std::fs::read_to_string(&gi_path) {
        Ok(c) => c,
        Err(_) => {
            issues.push(HealthIssue::warn(
                "NO_GITIGNORE",
                "No .gitignore found",
                "Create a .gitignore and add /.ticketry/ to prevent the \
                 index database from being accidentally committed. \
                 Run `ticketry fix` to create one.",
                true,
            ));
            return;
        }
    };

    let has_entry = content
        .lines()
        .any(|l| l.trim() == "/.ticketry/" || l.trim() == ".ticketry/");

    if !has_entry {
        issues.push(HealthIssue::warn(
            "GITIGNORE_MISSING_ENTRY",
            ".gitignore is missing /.ticketry/",
            "Add '/.ticketry/' to .gitignore so the index database \
             is not accidentally committed. Run `ticketry fix` to add it.",
            true,
        ));
    }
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
                    fixed.push("Added /.ticketry/ to .gitignore".to_string());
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
        return Err(crate::Error::Git(git2::Error::from_str(&format!("git rm --cached failed: {stderr}"))));
    }
    Ok(())
}

fn fix_gitignore(repo_root: &Path) -> Result<()> {
    use std::io::Write;
    let gi_path = repo_root.join(".gitignore");
    let entry = "/.ticketry/\n";
    if gi_path.exists() {
        let existing = std::fs::read_to_string(&gi_path)?;
        let mut f = std::fs::OpenOptions::new().append(true).open(&gi_path)?;
        if !existing.ends_with('\n') {
            f.write_all(b"\n")?;
        }
        f.write_all(entry.as_bytes())?;
    } else {
        std::fs::write(&gi_path, entry)?;
    }
    Ok(())
}
