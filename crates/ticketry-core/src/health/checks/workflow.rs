use std::path::Path;

use crate::Database;

use super::super::{HealthIssue, Severity};

use crate::workflow::{evaluate_rules, ProposedChange};

use super::super::helpers::ticket_fields_from_db;

/// Check each ticket's current state against all workflow rules whose
/// `on_transition_to` matches the ticket's current status.
///
/// This catches violations that entered the repo via direct file edits, git
/// merges, or external tools (e.g. a PR tool setting `pr_merged: true` after
/// the ticket was already cancelled). Unlike the pre-write guard in task-81,
/// this is a post-hoc audit that surfaces drift as health issues.
///
/// Performance: uses DB-indexed fields only — does **not** re-read ticket files.
pub(crate) fn check_workflow_rules(
    issues: &mut Vec<HealthIssue>,
    db: &Database,
    repo_root: &Path,
    branch: &str,
) {
    // Load config — no workflow rules if config absent or malformed.
    let config = match crate::config::Config::load(repo_root) {
        Ok(c) => c,
        Err(_) => return,
    };
    let rules = &config.workflow.rules;
    if rules.is_empty() {
        return;
    }

    // Query all tickets on this branch from the DB (no file I/O).
    let tickets = match db.query_tickets(&crate::TicketFilter {
        branch: Some(branch.to_string()),
        ..Default::default()
    }) {
        Ok(t) => t,
        Err(_) => return,
    };

    for ticket in &tickets {
        let fields = ticket_fields_from_db(ticket);
        // Construct a self-transition so rules whose `on_transition_to` equals
        // the current status fire against the ticket's current field values.
        let change = ProposedChange::StatusTransition {
            from: ticket.status.clone(),
            to: ticket.status.clone(),
        };
        let violations = evaluate_rules(&fields, &change, rules);
        for v in violations {
            let severity = match v.severity {
                crate::config::Severity::Error => Severity::Error,
                crate::config::Severity::Warn => Severity::Warning,
            };
            let detail = format!(
                "Ticket {slug} violates workflow rule '{code}': {message}\n\n\
                 Rule code: {code}\n\
                 Current status: {status}\n\
                 Remediation: adjust the ticket's fields or status to satisfy the rule, \
                 then commit the change.",
                slug = ticket.slug,
                code = v.code,
                message = v.message,
                status = ticket.status,
            );
            issues.push(HealthIssue {
                severity,
                code: "WORKFLOW_RULE_VIOLATION",
                title: format!(
                    "{}: rule '{}' violated ({})",
                    ticket.slug, v.code, ticket.status
                ),
                detail,
                fixable: false,
            });
        }
    }
}
