use std::path::Path;

use crate::Database;

use super::super::{HealthIssue, Severity};

/// YAML frontmatter field names that are inferred by ticketry (e.g. branch
/// comes from git, author from commit history). Putting these in YAML is
/// misleading since the value will be ignored in favor of the inferred one.
const RESERVED_EXTRA_FIELDS: &[&str] = &["branch", "author"];

/// Warn when tickets have YAML frontmatter fields whose names collide with
/// values that ticketry infers from context (git branch, commit author, etc.).
/// These fields end up in `extra` but are never used — ticketry always uses
/// the inferred value instead.
pub(crate) fn check_reserved_extra_fields(
    issues: &mut Vec<HealthIssue>,
    db: &Database,
    branch: &str,
) {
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
// ── Field schema violations (task-92) ───────────────────────────────────────

/// Check each ticket's `extra` fields against the `[[ticket_types]]` schema
/// declared in `.ticketry.toml`.
///
/// Tickets whose `ticket_type` has no matching config entry are skipped
/// (open-world assumption). Violations are always `fixable: false` — the user
/// must correct the ticket file manually.
pub(crate) fn check_field_schema(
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

    let tickets = match db.query_tickets(&crate::TicketFilter {
        branch: Some(branch.to_string()),
        ..Default::default()
    }) {
        Ok(t) => t,
        Err(_) => return,
    };

    for ticket in &tickets {
        let violations =
            crate::validation::validate_ticket_fields_with_lookup(ticket, &config.ticket_types);
        for v in violations {
            let detail = format!(
                "Ticket {slug} field schema violation: {problem}\n\n\
                 Field: {field}\n\
                 Ticket type: {ticket_type}\n\
                 Remediation: correct the '{field}' value in the ticket's YAML frontmatter.",
                slug = ticket.slug,
                problem = v.problem,
                field = v.field,
                ticket_type = ticket.ticket_type.as_deref().unwrap_or("(none)"),
            );
            issues.push(HealthIssue {
                severity: Severity::Error,
                code: "FIELD_SCHEMA_VIOLATION",
                title: format!("{}: field '{}' schema violation", ticket.slug, v.field),
                detail,
                fixable: false,
            });
        }
    }
}
