use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::{git, Database};

use super::super::HealthIssue;

/// Check for tickets whose status differs across branches (planning conflict).
///
/// Branches whose tip is a git ancestor of the current branch's tip are excluded
/// from comparison entirely: they're stale refs sitting underneath the current
/// history (already merged), not independent work that could have diverged.
pub(crate) fn check_status_conflicts(
    issues: &mut Vec<HealthIssue>,
    db: &Database,
    repo_root: &Path,
    current_branch: &str,
) {
    let divergent = match db.find_divergent_ticket_ids() {
        Ok(d) => d,
        Err(_) => return,
    };

    if divergent.is_empty() {
        return;
    }

    let current_tip = git::branch_tip(repo_root, current_branch).ok().flatten();
    let mut stale_cache: HashMap<String, bool> = HashMap::new();
    let mut is_stale = |branch: &str| -> bool {
        let Some(current_tip) = &current_tip else {
            return false;
        };
        if let Some(&cached) = stale_cache.get(branch) {
            return cached;
        }
        let stale = git::branch_tip(repo_root, branch)
            .ok()
            .flatten()
            .map(|tip| git::is_ancestor(repo_root, &tip, current_tip).unwrap_or(false))
            .unwrap_or(false);
        stale_cache.insert(branch.to_string(), stale);
        stale
    };

    // Group by ticket ID and build a report.
    let mut conflict_report = String::new();
    let mut conflict_count = 0usize;
    let mut seen: HashSet<String> = HashSet::new();

    for id in &divergent {
        if !seen.insert(id.clone()) {
            continue;
        }
        if let Ok(states) = db.get_ticket_branch_states(id) {
            let live_states: Vec<&(String, String)> = states
                .iter()
                .filter(|(b, _)| b == current_branch || !is_stale(b))
                .collect();

            let distinct_statuses: HashSet<&str> =
                live_states.iter().map(|(_, s)| s.as_str()).collect();
            if distinct_statuses.len() <= 1 {
                continue;
            }

            let current_status = live_states
                .iter()
                .find(|(b, _)| b == current_branch)
                .map(|(_, s)| s.as_str())
                .unwrap_or("(absent)");

            let other_states: Vec<String> = live_states
                .iter()
                .filter(|(b, _)| b != current_branch)
                .map(|(b, s)| format!("{b}: {s}"))
                .collect();

            if !other_states.is_empty() {
                conflict_count += 1;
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
            format!("{conflict_count} ticket(s) have conflicting statuses across branches"),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ticket::Ticket;
    use chrono::Utc;
    use std::process::Command;
    use tempfile::TempDir;

    fn init_repo(dir: &Path) {
        Command::new("git")
            .args(["init", "-b", "master"])
            .current_dir(dir)
            .output()
            .expect("git init");
        Command::new("git")
            .args(["config", "user.email", "test@example.com"])
            .current_dir(dir)
            .output()
            .expect("git config email");
        Command::new("git")
            .args(["config", "user.name", "Test User"])
            .current_dir(dir)
            .output()
            .expect("git config name");
    }

    fn commit(dir: &Path, message: &str) {
        std::fs::write(dir.join(format!("{message}.txt")), "x").unwrap();
        Command::new("git")
            .args(["add", "-A"])
            .current_dir(dir)
            .output()
            .expect("git add");
        Command::new("git")
            .args(["commit", "-m", message])
            .current_dir(dir)
            .output()
            .expect("git commit");
    }

    fn make_ticket(id: &str, branch: &str, status: &str) -> Ticket {
        Ticket {
            id: id.to_string(),
            slug: "task-1".to_string(),
            status: status.to_string(),
            branch: branch.to_string(),
            title: "Test ticket".to_string(),
            assignee: None,
            labels: vec![],
            milestones: vec![],
            relations: std::collections::BTreeMap::new(),
            depends_on: vec![],
            priority: None,
            acceptance_criteria: vec![],
            plan: None,
            notes: vec![],
            final_summary: None,
            references: vec![],
            ticket_type: None,
            is_milestone: false,
            parent_id: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            path: std::path::PathBuf::from("/tmp/task-1.task.md"),
            description: String::new(),
            extra: std::collections::BTreeMap::new(),
        }
    }

    /// Reproduces the false positive: `stale` was branched off master and never
    /// touched the ticket again, while master moved the ticket todo -> done. A
    /// third branch (`other`) holds genuinely different, non-ancestor state.
    /// The stale branch must be excluded from the report entirely.
    #[test]
    fn stale_ancestor_branch_is_excluded_from_conflict_report() {
        let dir = TempDir::new().unwrap();
        init_repo(dir.path());
        commit(dir.path(), "initial");

        Command::new("git")
            .args(["branch", "stale"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        Command::new("git")
            .args(["checkout", "-b", "other"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        commit(dir.path(), "diverge other");

        Command::new("git")
            .args(["checkout", "master"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        commit(dir.path(), "advance master");

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        db.upsert_ticket(&make_ticket("id-1", "master", "done"))
            .unwrap();
        db.upsert_ticket(&make_ticket("id-1", "stale", "todo"))
            .unwrap();
        db.upsert_ticket(&make_ticket("id-1", "other", "blocked"))
            .unwrap();

        let mut issues = Vec::new();
        check_status_conflicts(&mut issues, &db, dir.path(), "master");

        assert_eq!(issues.len(), 1);
        let detail = &issues[0].detail;
        assert!(
            detail.contains("other: blocked"),
            "genuinely divergent branch must still be reported: {detail}"
        );
        assert!(
            !detail.contains("stale:"),
            "stale ancestor branch must be excluded: {detail}"
        );
    }

    /// When every other branch is a stale ancestor, there's no real conflict at all.
    #[test]
    fn no_issue_when_all_other_branches_are_stale_ancestors() {
        let dir = TempDir::new().unwrap();
        init_repo(dir.path());
        commit(dir.path(), "initial");

        Command::new("git")
            .args(["branch", "stale-a"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        Command::new("git")
            .args(["branch", "stale-b"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        commit(dir.path(), "advance master");

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        db.upsert_ticket(&make_ticket("id-1", "master", "done"))
            .unwrap();
        db.upsert_ticket(&make_ticket("id-1", "stale-a", "todo"))
            .unwrap();
        db.upsert_ticket(&make_ticket("id-1", "stale-b", "todo"))
            .unwrap();

        let mut issues = Vec::new();
        check_status_conflicts(&mut issues, &db, dir.path(), "master");

        assert!(issues.is_empty(), "all-stale conflict must be suppressed");
    }
}
