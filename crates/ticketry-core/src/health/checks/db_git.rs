use std::path::Path;

use super::super::HealthIssue;

/// Check that `.ticketry/index.db` is not tracked by git.
pub(crate) fn check_db_not_tracked(issues: &mut Vec<HealthIssue>, repo_root: &Path) {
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
pub(crate) fn check_gitignore(issues: &mut Vec<HealthIssue>, repo_root: &Path) {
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
