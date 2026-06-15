//! CLI-layer workflow rule guard.
//!
//! Projects a [`Ticket`] into the [`TicketFields`] map expected by
//! [`ticketry_core::workflow::evaluate_rules`], then provides helpers for
//! printing violations and deciding whether to block a mutation.
//!
//! The projection lives here (not in core) because task-82 needs a similar map
//! for health checks and will add its own in core. Keeping this one in the CLI
//! avoids a merge conflict; a future task can deduplicate.

use std::collections::BTreeMap;

use serde_json::Value as JsonValue;
use ticketry_core::{
    config::Severity,
    workflow::{ProposedChange, RuleViolation, TicketFields},
    Config, Ticket,
};

/// Project a [`Ticket`]'s typed frontmatter fields and `extra` catch-all into
/// a [`TicketFields`] map suitable for [`ticketry_core::workflow::evaluate_rules`].
///
/// All standard fields that callers might guard on are included. Values are
/// serialised via [`serde_json`]; any that fail conversion are silently
/// omitted (they cannot participate in comparisons anyway).
pub fn ticket_fields(ticket: &Ticket) -> TicketFields {
    let mut map: BTreeMap<String, JsonValue> = BTreeMap::new();

    macro_rules! insert_str {
        ($key:expr, $val:expr) => {
            map.insert($key.to_string(), JsonValue::String($val.to_string()));
        };
    }
    macro_rules! insert_opt_str {
        ($key:expr, $val:expr) => {
            if let Some(v) = $val {
                map.insert($key.to_string(), JsonValue::String(v.to_string()));
            }
        };
    }

    insert_str!("id", &ticket.id);
    insert_str!("slug", &ticket.slug);
    insert_str!("status", &ticket.status);
    insert_str!("title", &ticket.title);
    insert_opt_str!("assignee", ticket.assignee.as_deref());
    insert_opt_str!("priority", ticket.priority.as_ref().map(|p| p.to_string()));
    insert_opt_str!("plan", ticket.plan.as_deref());
    insert_opt_str!("final_summary", ticket.final_summary.as_deref());
    insert_opt_str!("ticket_type", ticket.ticket_type.as_deref());

    if ticket.is_milestone {
        map.insert("is_milestone".to_string(), JsonValue::Bool(true));
    }

    // `extra` catch-all: arbitrary user-defined YAML fields.
    for (k, v) in &ticket.extra {
        // Convert serde_yaml::Value → serde_json::Value via JSON round-trip.
        if let Ok(s) = serde_json::to_string(v) {
            if let Ok(jv) = serde_json::from_str::<JsonValue>(&s) {
                map.insert(k.clone(), jv);
            }
        }
    }

    map
}

/// Evaluate workflow rules and print any violations to stderr.
///
/// Returns `true` if there are any `Error`-severity violations (the caller
/// should abort without writing), `false` otherwise.
///
/// Warning-severity violations are printed but do NOT cause a `true` return.
pub fn check_violations(ticket: &Ticket, change: &ProposedChange, config: &Config) -> bool {
    let fields = ticket_fields(ticket);
    let violations =
        ticketry_core::workflow::evaluate_rules(&fields, change, &config.workflow.rules);

    if violations.is_empty() {
        return false;
    }

    let mut has_error = false;
    for v in &violations {
        print_violation(v, ticket);
        if v.severity == Severity::Error {
            has_error = true;
        }
    }
    has_error
}

/// Validate `ticket.extra` fields against the configured field schema for its type.
///
/// Returns `true` if there are any `Error`-severity violations (the caller
/// should abort without writing). Prints each violation to stderr.
///
/// When the ticket has no `ticket_type`, or the type has no matching config
/// entry, this is a no-op and returns `false`.
pub fn check_field_schema_violations(ticket: &Ticket, config: &Config) -> bool {
    let violations =
        ticketry_core::validate_ticket_fields_with_lookup(ticket, &config.ticket_types);

    if violations.is_empty() {
        return false;
    }

    for v in &violations {
        eprintln!("error[FIELD_SCHEMA]: {}", v.problem);
        eprintln!(
            "  → fix: set the correct value for '{}' in the ticket's YAML frontmatter",
            v.field
        );
    }
    true
}

/// Print a single [`RuleViolation`] to stderr in the canonical format:
/// ```
/// error[RULE_CODE]: <message>
///   → to satisfy: ticketry set <slug> <field>=<value>
/// ```
/// or `warning[...]` for non-blocking violations.
fn print_violation(v: &RuleViolation, ticket: &Ticket) {
    let level = match v.severity {
        Severity::Error => "error",
        Severity::Warn => "warning",
    };
    eprintln!("{}[{}]: {}", level, v.code, v.message);
    eprintln!(
        "  → to satisfy: ticketry set {} <field>=<value>",
        ticket.slug
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use ticketry_core::{
        config::{Condition, Severity, WorkflowRule},
        workflow::{evaluate_rules, ProposedChange},
    };

    /// Build a minimal `Ticket` for testing.
    fn make_ticket(status: &str, assignee: Option<&str>) -> Ticket {
        Ticket {
            id: "test-uuid-0001".to_string(),
            slug: "task-1".to_string(),
            status: status.to_string(),
            parent_id: None,
            is_milestone: false,
            title: "Test ticket".to_string(),
            assignee: assignee.map(|s| s.to_string()),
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
            created_at: Utc::now(),
            updated_at: Utc::now(),
            extra: Default::default(),
            path: std::path::PathBuf::from("/tmp/task-1.task.md"),
            branch: "master".to_string(),
            description: String::new(),
        }
    }

    fn rule_require_assignee_for_done() -> WorkflowRule {
        WorkflowRule {
            code: "ASSIGNEE_REQUIRED".to_string(),
            on_transition_to: "done".to_string(),
            require: Some(Condition {
                field: Some("assignee".to_string()),
                present: Some(true),
                ..Default::default()
            }),
            require_all: None,
            forbid_if: None,
            message: "assignee must be set before marking done".to_string(),
            severity: Severity::Error,
        }
    }

    // ── ticket_fields projection ───────────────────────────────────────────

    #[test]
    fn projects_standard_fields() {
        let ticket = make_ticket("todo", Some("alice"));
        let fields = ticket_fields(&ticket);
        assert_eq!(
            fields.get("status"),
            Some(&serde_json::Value::String("todo".to_string()))
        );
        assert_eq!(
            fields.get("assignee"),
            Some(&serde_json::Value::String("alice".to_string()))
        );
    }

    #[test]
    fn absent_optional_fields_not_in_map() {
        let ticket = make_ticket("todo", None);
        let fields = ticket_fields(&ticket);
        assert!(!fields.contains_key("assignee"));
        assert!(!fields.contains_key("plan"));
    }

    #[test]
    fn extra_fields_are_included() {
        let mut ticket = make_ticket("todo", None);
        ticket.extra.insert(
            "reviewed_by".to_string(),
            serde_yaml::Value::String("bob".to_string()),
        );
        let fields = ticket_fields(&ticket);
        assert_eq!(
            fields.get("reviewed_by"),
            Some(&serde_json::Value::String("bob".to_string()))
        );
    }

    // ── evaluate_rules integration with projected fields ───────────────────

    #[test]
    fn violation_fires_when_assignee_absent_on_done_transition() {
        let ticket = make_ticket("todo", None);
        let fields = ticket_fields(&ticket);
        let change = ProposedChange::StatusTransition {
            from: "todo".to_string(),
            to: "done".to_string(),
        };
        let rules = vec![rule_require_assignee_for_done()];
        let violations = evaluate_rules(&fields, &change, &rules);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].code, "ASSIGNEE_REQUIRED");
        assert_eq!(violations[0].severity, Severity::Error);
    }

    #[test]
    fn no_violation_when_assignee_present_on_done_transition() {
        let ticket = make_ticket("todo", Some("alice"));
        let fields = ticket_fields(&ticket);
        let change = ProposedChange::StatusTransition {
            from: "todo".to_string(),
            to: "done".to_string(),
        };
        let rules = vec![rule_require_assignee_for_done()];
        let violations = evaluate_rules(&fields, &change, &rules);
        assert!(violations.is_empty());
    }

    #[test]
    fn no_violation_when_transitioning_to_different_status() {
        // Transitioning to "in-progress" must not fire the "done" rule.
        let ticket = make_ticket("todo", None);
        let fields = ticket_fields(&ticket);
        let change = ProposedChange::StatusTransition {
            from: "todo".to_string(),
            to: "in-progress".to_string(),
        };
        let rules = vec![rule_require_assignee_for_done()];
        let violations = evaluate_rules(&fields, &change, &rules);
        assert!(violations.is_empty());
    }

    #[test]
    fn field_set_never_triggers_transition_rule() {
        let ticket = make_ticket("todo", None);
        let fields = ticket_fields(&ticket);
        let change = ProposedChange::FieldSet {
            name: "status".to_string(),
            value: serde_json::json!("done"),
        };
        let rules = vec![rule_require_assignee_for_done()];
        let violations = evaluate_rules(&fields, &change, &rules);
        assert!(
            violations.is_empty(),
            "FieldSet must not trigger on_transition_to"
        );
    }
}
