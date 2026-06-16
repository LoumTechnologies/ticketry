use std::collections::HashSet;

use crate::Database;

use super::super::HealthIssue;

/// Check for tickets whose status differs across branches (planning conflict).
pub(crate) fn check_status_conflicts(
    issues: &mut Vec<HealthIssue>,
    db: &Database,
    current_branch: &str,
) {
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
