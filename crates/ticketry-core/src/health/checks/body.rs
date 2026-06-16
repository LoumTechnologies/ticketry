use std::path::Path;

use crate::Database;

use super::super::{HealthIssue, Severity};

use crate::config::Severity as ConfigSeverity;
use crate::markdown::body_rule_violations;

// ── Body heading rule violations (task-99) ───────────────────────────────────

/// Scan all ticket bodies on the current branch and report any that violate
/// `body_rules` configured in `[[ticket_types]]`.
///
/// If no ticket type has a non-empty `body_rules` list, this check is a no-op
/// (zero body parsing, zero allocation). Each violation yields one
/// [`HealthIssue`] with `fixable = false` (adding content requires human
/// judgment). Severity is mapped from the rule: `Error` → `Severity::Error`,
/// `Warn` → `Severity::Warning`.
pub(crate) fn check_body_rules(
    issues: &mut Vec<HealthIssue>,
    db: &Database,
    repo_root: &Path,
    branch: &str,
) {
    let config = match crate::config::Config::load(repo_root) {
        Ok(c) => c,
        Err(_) => return,
    };

    // Fast-path: no types with body_rules → nothing to do.
    let has_body_rules = config.ticket_types.iter().any(|t| !t.body_rules.is_empty());
    if !has_body_rules {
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
        let type_name = match ticket.ticket_type.as_deref() {
            Some(t) => t,
            None => continue,
        };
        let type_cfg = match config.ticket_types.iter().find(|t| t.name == type_name) {
            Some(c) => c,
            None => continue,
        };
        if type_cfg.body_rules.is_empty() {
            continue;
        }

        let violations = body_rule_violations(&ticket.description, &type_cfg.body_rules);
        for v in violations {
            let (severity, severity_label) = match v.rule.severity {
                ConfigSeverity::Error => (Severity::Error, "error"),
                ConfigSeverity::Warn => (Severity::Warning, "warning"),
            };
            let detail = format!(
                "Ticket {slug} (type '{ticket_type}') is missing a required heading.\n\n\
                 Expected: a level-{level} heading with text '{heading}' (case-insensitive).\n\
                 Severity: {severity_label}\n\n\
                 Remediation: add a '{heading}' heading at level {level} to the ticket body.",
                slug = ticket.slug,
                ticket_type = type_name,
                level = v.rule.level,
                heading = v.rule.heading,
                severity_label = severity_label,
            );
            issues.push(HealthIssue {
                severity,
                code: "BODY_RULE_VIOLATION",
                title: format!(
                    "{}: missing required heading '{}' (level {})",
                    ticket.slug, v.rule.heading, v.rule.level
                ),
                detail,
                fixable: false,
            });
        }
    }
}
