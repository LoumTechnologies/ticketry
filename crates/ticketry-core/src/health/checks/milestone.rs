use std::path::Path;


use super::super::HealthIssue;

/// Detect ticket files still using the legacy milestone format.
pub(crate) fn check_milestone_migration(issues: &mut Vec<HealthIssue>, repo_root: &Path) {
    let legacy = match crate::milestone_migration::find_legacy_files(repo_root) {
        Ok(f) => f,
        Err(_) => return,
    };
    if legacy.is_empty() {
        return;
    }

    let mut detail = String::from(
        "Some ticket files use the legacy milestone format. \
         Run `ticketry fix` to migrate them to `ticket_type: milestone` and \
         `relations.contains`.\n",
    );
    for item in &legacy {
        let rel = item
            .path
            .strip_prefix(repo_root)
            .unwrap_or(&item.path)
            .display();
        detail.push_str(&format!("\n  {rel}: {}", item.reasons.join(", ")));
    }

    issues.push(HealthIssue::warn(
        "MILESTONE_MIGRATION",
        format!(
            "{} ticket file(s) use legacy milestone format",
            legacy.len()
        ),
        detail,
        true,
    ));
}
