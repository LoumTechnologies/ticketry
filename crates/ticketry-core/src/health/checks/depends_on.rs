
use crate::Database;

use super::super::HealthIssue;

/// Check for depends_on entries that use slugs instead of UUIDs.
pub(crate) fn check_depends_on_slugs(issues: &mut Vec<HealthIssue>, db: &Database, branch: &str) {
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
