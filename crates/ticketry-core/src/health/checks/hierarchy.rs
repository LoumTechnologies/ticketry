use std::path::Path;

use crate::Database;

use super::super::{HealthIssue, Severity};

// ── Hierarchy rule violations (task-93) ─────────────────────────────────────

/// Scan all parent-child ticket pairs on the current branch and report any
/// that violate `allowed_children` constraints in `[[ticket_types]]`.
///
/// If no `[[ticket_types]]` are configured, this check is a no-op. Tickets
/// whose type is not in the configuration are exempt (open-world assumption).
pub(crate) fn check_hierarchy_rules(
    issues: &mut Vec<HealthIssue>,
    db: &Database,
    repo_root: &Path,
    branch: &str,
) {
    let config = match crate::config::Config::load(repo_root) {
        Ok(c) => c,
        Err(_) => return,
    };
    if config.ticket_types.is_empty() {
        return;
    }

    // Fetch all tickets on this branch.
    let tickets = match db.query_tickets(&crate::TicketFilter {
        branch: Some(branch.to_string()),
        ..Default::default()
    }) {
        Ok(t) => t,
        Err(_) => return,
    };

    // Build a lookup: ticket UUID → ticket (for resolving parent types).
    let by_id: std::collections::HashMap<&str, &crate::Ticket> =
        tickets.iter().map(|t| (t.id.as_str(), t)).collect();

    for child in &tickets {
        let parent_id = match child.parent_id.as_deref() {
            Some(pid) => pid,
            None => continue,
        };

        let parent = match by_id.get(parent_id) {
            Some(p) => p,
            None => continue, // parent not on this branch — skip
        };

        // Both sides must have a configured type for the check to apply.
        let parent_type_name = match parent.ticket_type.as_deref() {
            Some(pt) => pt,
            None => continue, // parent untyped → exempt
        };
        let child_type_name = match child.ticket_type.as_deref() {
            Some(ct) => ct,
            None => continue, // child untyped → exempt
        };

        // Look up parent type config.
        let parent_cfg = match config
            .ticket_types
            .iter()
            .find(|t| t.name == parent_type_name)
        {
            Some(cfg) => cfg,
            None => continue, // parent type not configured → exempt
        };

        // If parent has no allowed_children restriction, anything goes.
        if parent_cfg.allowed_children.is_empty() {
            continue;
        }

        // Violation if child type not in allowed_children.
        if !parent_cfg
            .allowed_children
            .iter()
            .any(|ac| ac == child_type_name)
        {
            let detail = format!(
                "Ticket {child_slug} (type '{child_type}') has parent {parent_slug} (type \
                 '{parent_type}'), but {parent_type} does not allow {child_type} children.\n\n\
                 Remediation: change the parent_id or ticket_type in '{child_slug}' to satisfy \
                 the hierarchy constraint, or update [[ticket_types]] in .ticketry.toml.",
                child_slug = child.slug,
                child_type = child_type_name,
                parent_slug = parent.slug,
                parent_type = parent_type_name,
            );
            issues.push(HealthIssue {
                severity: Severity::Error,
                code: "HIERARCHY_VIOLATION",
                title: format!(
                    "{}: {} does not allow {} children (parent: {})",
                    child.slug, parent_type_name, child_type_name, parent.slug
                ),
                detail,
                fixable: false,
            });
        }
    }
}
