//! Per-type field schema validation (task-92).
//!
//! Validates a ticket's `extra` fields against the [`TicketTypeConfig`] for its
//! `ticket_type`. This is a **pure function** — no I/O, no side effects.
//!
//! ## Design
//!
//! - Tickets with no `ticket_type`, or whose type has no matching
//!   [`TicketTypeConfig`], skip validation entirely (open-world assumption at the
//!   type level).
//! - Unknown `extra` fields not declared in the schema are allowed
//!   (open-world assumption at the field level).
//! - Only `required`, `allowed_values` (for `enum` fields), and `pattern` (for
//!   `string` fields) are checked. Other `FieldType` variants (`boolean`,
//!   `integer`, `date`, `list`) are not type-checked here — that is body/deeper
//!   validation (task-99).

use regex::Regex;

use crate::config::{FieldConfig, FieldType, TicketTypeConfig};
use crate::ticket::Ticket;

/// A single schema violation for one field on one ticket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldViolation {
    /// Slug of the offending ticket.
    pub slug: String,
    /// Name of the offending field.
    pub field: String,
    /// Human-readable description of what went wrong.
    pub problem: String,
}

/// Validate `ticket.extra` fields against `type_config`.
///
/// Returns a list of violations. An empty list means the ticket satisfies the
/// schema. The function never returns an error — regex compile failures
/// produce a violation rather than panicking.
///
/// ### Skipping
/// Call sites must ensure they only call this when `ticket.ticket_type` matches
/// `type_config.name`. Callers that don't know the type should look up the
/// config themselves and skip validation if no config entry is found.
pub fn validate_ticket_fields(
    ticket: &Ticket,
    type_config: &TicketTypeConfig,
) -> Vec<FieldViolation> {
    let mut violations = Vec::new();

    for field_cfg in &type_config.fields {
        check_field(ticket, field_cfg, &mut violations);
    }

    violations
}

fn check_field(ticket: &Ticket, field_cfg: &FieldConfig, violations: &mut Vec<FieldViolation>) {
    let raw_value = ticket.extra.get(&field_cfg.name);

    // --- required check ---
    if field_cfg.required {
        let missing = match raw_value {
            None => true,
            Some(v) => is_null_or_empty(v),
        };
        if missing {
            violations.push(FieldViolation {
                slug: ticket.slug.clone(),
                field: field_cfg.name.clone(),
                problem: format!("required field '{}' is missing", field_cfg.name),
            });
            // No point validating further if the value is absent.
            return;
        }
    }

    let value = match raw_value {
        Some(v) => v,
        None => return, // optional and absent — nothing to check
    };

    // --- enum allowed_values check ---
    if field_cfg.field_type == FieldType::Enum && !field_cfg.allowed_values.is_empty() {
        let string_val = yaml_as_str(value);
        match string_val {
            Some(s) if !field_cfg.allowed_values.contains(&s.to_string()) => {
                violations.push(FieldViolation {
                    slug: ticket.slug.clone(),
                    field: field_cfg.name.clone(),
                    problem: format!(
                        "field '{}' has value '{}' which is not in allowed_values [{}]",
                        field_cfg.name,
                        s,
                        field_cfg.allowed_values.join(", ")
                    ),
                });
            }
            _ => {} // null/non-string values are not enum-checked further
        }
    }

    // --- string pattern check ---
    if field_cfg.field_type == FieldType::String {
        if let Some(ref pattern) = field_cfg.pattern {
            let string_val = yaml_as_str(value);
            if let Some(s) = string_val {
                match Regex::new(pattern) {
                    Ok(re) => {
                        if !re.is_match(s) {
                            violations.push(FieldViolation {
                                slug: ticket.slug.clone(),
                                field: field_cfg.name.clone(),
                                problem: format!(
                                    "field '{}' value '{}' does not match pattern '{}'",
                                    field_cfg.name, s, pattern
                                ),
                            });
                        }
                    }
                    Err(e) => {
                        // Bad regex in config — report as a violation so it surfaces.
                        violations.push(FieldViolation {
                            slug: ticket.slug.clone(),
                            field: field_cfg.name.clone(),
                            problem: format!(
                                "field '{}' pattern '{}' is an invalid regex: {}",
                                field_cfg.name, pattern, e
                            ),
                        });
                    }
                }
            }
        }
    }
}

/// Return `true` when a YAML value should be treated as absent for the purposes
/// of required-field checking.
fn is_null_or_empty(v: &serde_yaml::Value) -> bool {
    match v {
        serde_yaml::Value::Null => true,
        serde_yaml::Value::String(s) => s.trim().is_empty(),
        _ => false,
    }
}

/// Extract a string representation from a YAML value, if possible.
fn yaml_as_str(v: &serde_yaml::Value) -> Option<&str> {
    match v {
        serde_yaml::Value::String(s) => Some(s.as_str()),
        _ => None,
    }
}

/// Find the [`TicketTypeConfig`] for a ticket, if one exists.
///
/// Returns `None` when the ticket has no `ticket_type` or when no matching
/// config entry is found. Callers should skip validation in that case.
pub fn find_type_config<'a>(
    ticket: &Ticket,
    type_configs: &'a [TicketTypeConfig],
) -> Option<&'a TicketTypeConfig> {
    let ticket_type = ticket.ticket_type.as_deref()?;
    type_configs.iter().find(|tc| tc.name == ticket_type)
}

/// Run field schema validation if a type config exists for the ticket.
///
/// Convenience wrapper: looks up the type config and calls
/// [`validate_ticket_fields`]. Returns an empty vec when the ticket type is
/// unconfigured (open-world skip).
pub fn validate_ticket_fields_with_lookup(
    ticket: &Ticket,
    type_configs: &[TicketTypeConfig],
) -> Vec<FieldViolation> {
    match find_type_config(ticket, type_configs) {
        Some(tc) => validate_ticket_fields(ticket, tc),
        None => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{FieldConfig, FieldType, TicketTypeConfig};
    use crate::ticket::Ticket;
    use chrono::Utc;
    use std::collections::BTreeMap;

    fn make_ticket(
        slug: &str,
        ticket_type: Option<&str>,
        extra: BTreeMap<String, serde_yaml::Value>,
    ) -> Ticket {
        Ticket {
            id: format!("aaaaaaaa-0000-0000-0000-{:012}", slug.replace('-', "")),
            slug: slug.to_string(),
            status: "todo".to_string(),
            parent_id: None,
            is_milestone: false,
            title: "Test ticket".to_string(),
            ticket_type: ticket_type.map(|s| s.to_string()),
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
            created_at: Utc::now(),
            updated_at: Utc::now(),
            extra,
            path: std::path::PathBuf::from("/tmp/test.task.md"),
            branch: "main".to_string(),
            description: String::new(),
        }
    }

    fn make_type_config(fields: Vec<FieldConfig>) -> TicketTypeConfig {
        TicketTypeConfig {
            name: "bug".to_string(),
            prefix: "bug".to_string(),
            allowed_children: vec![],
            allowed_parents: vec![],
            relations: vec![],
            fields,
            body_rules: vec![],
        }
    }

    fn field(name: &str, field_type: FieldType, required: bool) -> FieldConfig {
        FieldConfig {
            name: name.to_string(),
            field_type,
            required,
            description: None,
            allowed_values: vec![],
            pattern: None,
        }
    }

    fn enum_field(name: &str, required: bool, allowed: Vec<&str>) -> FieldConfig {
        FieldConfig {
            name: name.to_string(),
            field_type: FieldType::Enum,
            required,
            description: None,
            allowed_values: allowed.into_iter().map(|s| s.to_string()).collect(),
            pattern: None,
        }
    }

    fn string_field_with_pattern(name: &str, required: bool, pattern: &str) -> FieldConfig {
        FieldConfig {
            name: name.to_string(),
            field_type: FieldType::String,
            required,
            description: None,
            allowed_values: vec![],
            pattern: Some(pattern.to_string()),
        }
    }

    // ── required field missing ───────────────────────────────────────────────

    #[test]
    fn required_field_missing_yields_violation() {
        let ticket = make_ticket("bug-1", Some("bug"), BTreeMap::new());
        let tc = make_type_config(vec![field("severity", FieldType::String, true)]);
        let violations = validate_ticket_fields(&ticket, &tc);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].field, "severity");
        assert!(violations[0].problem.contains("required"));
    }

    #[test]
    fn required_field_present_yields_no_violation() {
        let mut extra = BTreeMap::new();
        extra.insert(
            "severity".to_string(),
            serde_yaml::Value::String("high".to_string()),
        );
        let ticket = make_ticket("bug-1", Some("bug"), extra);
        let tc = make_type_config(vec![field("severity", FieldType::String, true)]);
        let violations = validate_ticket_fields(&ticket, &tc);
        assert!(violations.is_empty());
    }

    // ── enum allowed_values ──────────────────────────────────────────────────

    #[test]
    fn bad_enum_value_yields_violation() {
        let mut extra = BTreeMap::new();
        extra.insert(
            "priority".to_string(),
            serde_yaml::Value::String("critical".to_string()),
        );
        let ticket = make_ticket("bug-1", Some("bug"), extra);
        let tc = make_type_config(vec![enum_field(
            "priority",
            false,
            vec!["low", "medium", "high"],
        )]);
        let violations = validate_ticket_fields(&ticket, &tc);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].field, "priority");
        assert!(violations[0].problem.contains("allowed_values"));
    }

    #[test]
    fn valid_enum_value_yields_no_violation() {
        let mut extra = BTreeMap::new();
        extra.insert(
            "priority".to_string(),
            serde_yaml::Value::String("high".to_string()),
        );
        let ticket = make_ticket("bug-1", Some("bug"), extra);
        let tc = make_type_config(vec![enum_field(
            "priority",
            false,
            vec!["low", "medium", "high"],
        )]);
        let violations = validate_ticket_fields(&ticket, &tc);
        assert!(violations.is_empty());
    }

    // ── string pattern ───────────────────────────────────────────────────────

    #[test]
    fn pattern_mismatch_yields_violation() {
        let mut extra = BTreeMap::new();
        extra.insert(
            "jira_ref".to_string(),
            serde_yaml::Value::String("not-a-jira-ref".to_string()),
        );
        let ticket = make_ticket("bug-1", Some("bug"), extra);
        let tc = make_type_config(vec![string_field_with_pattern(
            "jira_ref",
            false,
            r"^[A-Z]+-[0-9]+$",
        )]);
        let violations = validate_ticket_fields(&ticket, &tc);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].field, "jira_ref");
        assert!(violations[0].problem.contains("pattern"));
    }

    #[test]
    fn pattern_match_yields_no_violation() {
        let mut extra = BTreeMap::new();
        extra.insert(
            "jira_ref".to_string(),
            serde_yaml::Value::String("PROJ-123".to_string()),
        );
        let ticket = make_ticket("bug-1", Some("bug"), extra);
        let tc = make_type_config(vec![string_field_with_pattern(
            "jira_ref",
            false,
            r"^[A-Z]+-[0-9]+$",
        )]);
        let violations = validate_ticket_fields(&ticket, &tc);
        assert!(violations.is_empty());
    }

    // ── ticket with no type → skip ───────────────────────────────────────────

    #[test]
    fn no_ticket_type_skips_validation_via_lookup() {
        let ticket = make_ticket("task-1", None, BTreeMap::new());
        let tc = make_type_config(vec![field("severity", FieldType::String, true)]);
        // Direct call: caller is responsible for only calling when type matches.
        // Use the convenience wrapper to test the skip behaviour.
        let type_configs = vec![tc];
        let violations = validate_ticket_fields_with_lookup(&ticket, &type_configs);
        assert!(
            violations.is_empty(),
            "ticket with no ticket_type must skip validation"
        );
    }

    #[test]
    fn unconfigured_ticket_type_skips_validation() {
        // ticket_type = "epic" but only "bug" is configured → skip.
        let ticket = make_ticket("epic-1", Some("epic"), BTreeMap::new());
        let tc = make_type_config(vec![field("severity", FieldType::String, true)]);
        let type_configs = vec![tc];
        let violations = validate_ticket_fields_with_lookup(&ticket, &type_configs);
        assert!(
            violations.is_empty(),
            "unconfigured type must skip validation"
        );
    }

    // ── unknown extra fields are allowed ────────────────────────────────────

    #[test]
    fn unknown_extra_field_is_allowed() {
        let mut extra = BTreeMap::new();
        // "unknown_field" is not in the schema but must be silently allowed.
        extra.insert(
            "unknown_field".to_string(),
            serde_yaml::Value::String("whatever".to_string()),
        );
        let ticket = make_ticket("bug-1", Some("bug"), extra);
        // Schema only declares "severity"; "unknown_field" must not cause a violation.
        let tc = make_type_config(vec![field("severity", FieldType::String, false)]);
        let violations = validate_ticket_fields(&ticket, &tc);
        assert!(violations.is_empty(), "unknown fields must be allowed");
    }

    // ── null / empty string treated as missing for required check ────────────

    #[test]
    fn null_value_treated_as_missing_for_required_field() {
        let mut extra = BTreeMap::new();
        extra.insert("severity".to_string(), serde_yaml::Value::Null);
        let ticket = make_ticket("bug-1", Some("bug"), extra);
        let tc = make_type_config(vec![field("severity", FieldType::String, true)]);
        let violations = validate_ticket_fields(&ticket, &tc);
        assert_eq!(violations.len(), 1);
        assert!(violations[0].problem.contains("required"));
    }

    #[test]
    fn empty_string_treated_as_missing_for_required_field() {
        let mut extra = BTreeMap::new();
        extra.insert(
            "severity".to_string(),
            serde_yaml::Value::String("   ".to_string()),
        );
        let ticket = make_ticket("bug-1", Some("bug"), extra);
        let tc = make_type_config(vec![field("severity", FieldType::String, true)]);
        let violations = validate_ticket_fields(&ticket, &tc);
        assert_eq!(violations.len(), 1);
        assert!(violations[0].problem.contains("required"));
    }
}
