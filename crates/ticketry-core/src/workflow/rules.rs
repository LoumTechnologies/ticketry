use std::collections::BTreeMap;

use serde_json::Value as JsonValue;

use crate::config::{Condition, Severity, WorkflowRule};

pub type TicketFields = BTreeMap<String, JsonValue>;

/// A change a caller is proposing to apply to a ticket.
///
/// Only [`ProposedChange::StatusTransition`] can trigger `on_transition_to`
/// rules. [`ProposedChange::FieldSet`] is modelled for completeness and future
/// field-level guards, but current workflow rules are all status-transition
/// guards, so a `FieldSet` produces no violations today.
#[derive(Debug, Clone, PartialEq)]
pub enum ProposedChange {
    /// A status change from `from` to `to`. Triggers rules whose
    /// `on_transition_to` equals `to`.
    StatusTransition { from: String, to: String },
    /// A single field being set to `value`. Does **not** trigger
    /// `on_transition_to` rules.
    FieldSet { name: String, value: JsonValue },
}

/// A single rule violation produced by [`evaluate_rules`].
///
/// Workflow violations always require human action, so `fixable` is always
/// `false` — there is no automatic remediation for a blocked transition.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleViolation {
    /// The offending rule's machine-readable `code`.
    pub code: String,
    /// The rule's user-facing `message`.
    pub message: String,
    /// Whether the violation blocks (`Error`) or merely warns (`Warn`).
    pub severity: Severity,
    /// Always `false`: workflow violations are never auto-fixable.
    pub fixable: bool,
}

/// Evaluate `rules` against a `proposed_change` over a ticket's `fields`.
///
/// Returns **every** matching violation (not just the first). The function is
/// pure: it performs no I/O, no allocation on the zero-violation path beyond the
/// returned empty `Vec` (which itself does not allocate), and depends only on
/// its arguments.
///
/// Triggering semantics:
/// * [`ProposedChange::StatusTransition { to, .. }`] fires a rule iff
///   `rule.on_transition_to == to`.
/// * [`ProposedChange::FieldSet`] fires no `on_transition_to` rules.
///
/// Once a rule fires, it is *violated* when its condition slot fails:
/// * `require` — the single condition must hold, else violation.
/// * `require_all` — **all** conditions must hold (logical AND), else violation.
/// * `forbid_if` — the condition must **not** hold, else violation.
///
/// A rule with none of the three slots set can never be violated and is skipped
/// (config load-time validation enforces exactly-one, so this is defensive).
pub fn evaluate_rules(
    fields: &TicketFields,
    proposed_change: &ProposedChange,
    rules: &[WorkflowRule],
) -> Vec<RuleViolation> {
    let target_status = match proposed_change {
        ProposedChange::StatusTransition { to, .. } => to.as_str(),
        // Field sets never trigger transition guards.
        ProposedChange::FieldSet { .. } => return Vec::new(),
    };

    let mut violations = Vec::new();
    for rule in rules {
        if rule.on_transition_to != target_status {
            continue;
        }
        if rule_is_violated(rule, fields) {
            violations.push(RuleViolation {
                code: rule.code.clone(),
                message: rule.message.clone(),
                severity: rule.severity,
                fixable: false,
            });
        }
    }
    violations
}

/// Determine whether a *fired* rule is violated by the current `fields`.
fn rule_is_violated(rule: &WorkflowRule, fields: &TicketFields) -> bool {
    if let Some(cond) = &rule.require {
        // Block unless the condition holds.
        return !condition_holds(cond, fields);
    }
    if let Some(conds) = &rule.require_all {
        // Block unless *all* conditions hold (AND).
        return !conds.iter().all(|c| condition_holds(c, fields));
    }
    if let Some(cond) = &rule.forbid_if {
        // Block if the condition holds.
        return condition_holds(cond, fields);
    }
    // No condition slot set: cannot be violated.
    false
}

/// Evaluate a single condition against the ticket fields.
///
/// A condition inspects the field named by `cond.field`. The `status`, and
/// `becomes` keys are part of the shared automation vocabulary and are ignored
/// by workflow-rule evaluation. A condition with no `field` (and thus nothing to
/// inspect) does not hold.
pub(crate) fn condition_holds(cond: &Condition, fields: &TicketFields) -> bool {
    let Some(field_name) = cond.field.as_deref() else {
        // Status / automation-only conditions are not meaningful for rules.
        return false;
    };

    let value = lookup(fields, field_name);

    // `present` matcher.
    if let Some(want_present) = cond.present {
        return value.is_some() == want_present;
    }

    // `eq` matcher.
    if let Some(expected) = &cond.eq {
        return match value {
            Some(actual) => scalar_eq(actual, expected),
            None => false,
        };
    }

    // `one_of` matcher (case-insensitive for string fields).
    if let Some(options) = &cond.one_of {
        return match value {
            Some(actual) => options.iter().any(|opt| scalar_eq(actual, opt)),
            None => false,
        };
    }

    // No matcher set (e.g. an automation-only `becomes`): does not hold for
    // rule evaluation.
    false
}

/// Look up a field, treating an explicit JSON `null` as absent.
fn lookup<'a>(fields: &'a TicketFields, name: &str) -> Option<&'a JsonValue> {
    match fields.get(name) {
        Some(JsonValue::Null) | None => None,
        Some(v) => Some(v),
    }
}

/// Compare a ticket field value (`serde_json`) against a rule literal
/// (`toml::Value`).
///
/// String comparisons are **case-insensitive**; all other scalar kinds compare
/// by value. Cross-kind comparisons (e.g. string vs. bool) never match.
fn scalar_eq(actual: &JsonValue, expected: &toml::Value) -> bool {
    match (actual, expected) {
        // Case-insensitive string equality.
        (JsonValue::String(a), toml::Value::String(b)) => a.eq_ignore_ascii_case(b),

        // Booleans.
        (JsonValue::Bool(a), toml::Value::Boolean(b)) => a == b,

        // Integers.
        (JsonValue::Number(a), toml::Value::Integer(b)) => a.as_i64() == Some(*b),

        // Floats (and integer-as-float). Compare via f64.
        (JsonValue::Number(a), toml::Value::Float(b)) => a.as_f64() == Some(*b),

        // Datetimes / arrays / tables have no scalar field analogue: compare by
        // their string rendering as a last resort so a literal datetime can
        // still match a string-stored field, case-insensitively.
        (JsonValue::String(a), toml::Value::Datetime(b)) => a.eq_ignore_ascii_case(&b.to_string()),

        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Condition;
    use serde_json::json;

    /// Build a `Condition` inspecting `field` with the given matcher applied via
    /// the closure, keeping the test rules terse.
    fn cond(field: &str) -> Condition {
        Condition {
            field: Some(field.to_string()),
            ..Default::default()
        }
    }

    fn rule_require(code: &str, to: &str, condition: Condition) -> WorkflowRule {
        WorkflowRule {
            code: code.to_string(),
            on_transition_to: to.to_string(),
            require: Some(condition),
            require_all: None,
            forbid_if: None,
            message: format!("{code} message"),
            severity: Severity::Error,
        }
    }

    fn status_to(to: &str) -> ProposedChange {
        ProposedChange::StatusTransition {
            from: "todo".to_string(),
            to: to.to_string(),
        }
    }

    fn fields_of(pairs: &[(&str, JsonValue)]) -> TicketFields {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    #[test]
    fn empty_rule_list_yields_no_violations() {
        let fields = fields_of(&[]);
        let out = evaluate_rules(&fields, &status_to("done"), &[]);
        assert!(out.is_empty());
    }

    #[test]
    fn require_present_match_no_violation() {
        let rule = rule_require(
            "reviewer-required",
            "in-progress",
            Condition {
                present: Some(true),
                ..cond("reviewer")
            },
        );
        let fields = fields_of(&[("reviewer", json!("alice"))]);
        let out = evaluate_rules(&fields, &status_to("in-progress"), &[rule]);
        assert!(
            out.is_empty(),
            "field present -> require holds -> no violation"
        );
    }

    #[test]
    fn require_present_miss_produces_violation() {
        let rule = rule_require(
            "reviewer-required",
            "in-progress",
            Condition {
                present: Some(true),
                ..cond("reviewer")
            },
        );
        let fields = fields_of(&[]); // reviewer absent
        let out = evaluate_rules(&fields, &status_to("in-progress"), &[rule]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].code, "reviewer-required");
        assert_eq!(out[0].severity, Severity::Error);
        assert!(!out[0].fixable);
    }

    #[test]
    fn rule_does_not_fire_for_other_target_status() {
        let rule = rule_require(
            "reviewer-required",
            "in-progress",
            Condition {
                present: Some(true),
                ..cond("reviewer")
            },
        );
        // Transition to a *different* status -> rule never fires.
        let fields = fields_of(&[]);
        let out = evaluate_rules(&fields, &status_to("done"), &[rule]);
        assert!(out.is_empty());
    }

    #[test]
    fn field_set_does_not_trigger_transition_rules() {
        let rule = rule_require(
            "reviewer-required",
            "in-progress",
            Condition {
                present: Some(true),
                ..cond("reviewer")
            },
        );
        let change = ProposedChange::FieldSet {
            name: "status".to_string(),
            value: json!("in-progress"),
        };
        let fields = fields_of(&[]);
        let out = evaluate_rules(&fields, &change, &[rule]);
        assert!(
            out.is_empty(),
            "FieldSet must not trigger on_transition_to rules"
        );
    }

    #[test]
    fn one_of_is_case_insensitive_for_strings() {
        let rule = rule_require(
            "reviewer-allowlist",
            "in-progress",
            Condition {
                one_of: Some(vec![
                    toml::Value::String("Alice".to_string()),
                    toml::Value::String("Bob".to_string()),
                ]),
                ..cond("reviewer")
            },
        );
        // Stored as lowercase; allowlist uses different casing -> must still match.
        let fields = fields_of(&[("reviewer", json!("alice"))]);
        let out = evaluate_rules(&fields, &status_to("in-progress"), &[rule]);
        assert!(out.is_empty(), "case-insensitive membership should hold");
    }

    #[test]
    fn one_of_miss_produces_violation() {
        let rule = rule_require(
            "reviewer-allowlist",
            "in-progress",
            Condition {
                one_of: Some(vec![toml::Value::String("alice".to_string())]),
                ..cond("reviewer")
            },
        );
        let fields = fields_of(&[("reviewer", json!("carol"))]);
        let out = evaluate_rules(&fields, &status_to("in-progress"), &[rule]);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn require_all_is_logical_and() {
        let rule = WorkflowRule {
            code: "tested-before-merge".to_string(),
            on_transition_to: "done".to_string(),
            require: None,
            require_all: Some(vec![
                Condition {
                    eq: Some(toml::Value::Boolean(true)),
                    ..cond("tested")
                },
                Condition {
                    present: Some(true),
                    ..cond("reviewer")
                },
            ]),
            forbid_if: None,
            message: "must be tested and reviewed".to_string(),
            severity: Severity::Error,
        };

        // Both hold -> no violation.
        let ok = fields_of(&[("tested", json!(true)), ("reviewer", json!("alice"))]);
        assert!(evaluate_rules(&ok, &status_to("done"), std::slice::from_ref(&rule)).is_empty());

        // One missing -> violation.
        let partial = fields_of(&[("tested", json!(true))]);
        assert_eq!(
            evaluate_rules(&partial, &status_to("done"), &[rule]).len(),
            1
        );
    }

    #[test]
    fn forbid_if_blocks_when_condition_holds() {
        let rule = WorkflowRule {
            code: "no-cancel-after-merge".to_string(),
            on_transition_to: "cancelled".to_string(),
            require: None,
            require_all: None,
            forbid_if: Some(Condition {
                present: Some(true),
                ..cond("merged_at")
            }),
            message: "merged work cannot be cancelled".to_string(),
            severity: Severity::Error,
        };

        // merged_at present -> forbidden -> violation.
        let merged = fields_of(&[("merged_at", json!("2026-01-01"))]);
        assert_eq!(
            evaluate_rules(
                &merged,
                &status_to("cancelled"),
                std::slice::from_ref(&rule)
            )
            .len(),
            1
        );

        // merged_at absent -> allowed.
        let unmerged = fields_of(&[]);
        assert!(evaluate_rules(&unmerged, &status_to("cancelled"), &[rule]).is_empty());
    }

    #[test]
    fn returns_all_matching_violations_not_just_first() {
        let rules = vec![
            rule_require(
                "rule-a",
                "done",
                Condition {
                    present: Some(true),
                    ..cond("a")
                },
            ),
            rule_require(
                "rule-b",
                "done",
                Condition {
                    present: Some(true),
                    ..cond("b")
                },
            ),
            // Different target status -> should NOT fire.
            rule_require(
                "rule-c",
                "archived",
                Condition {
                    present: Some(true),
                    ..cond("c")
                },
            ),
        ];
        let fields = fields_of(&[]); // a, b both absent
        let out = evaluate_rules(&fields, &status_to("done"), &rules);
        let codes: Vec<&str> = out.iter().map(|v| v.code.as_str()).collect();
        assert_eq!(codes, vec!["rule-a", "rule-b"]);
    }

    #[test]
    fn unknown_field_is_treated_as_absent_no_panic() {
        // `eq` against a field that does not exist -> condition fails -> require
        // is violated, but importantly nothing panics.
        let rule = rule_require(
            "needs-x",
            "done",
            Condition {
                eq: Some(toml::Value::String("yes".to_string())),
                ..cond("nonexistent_field")
            },
        );
        let fields = fields_of(&[("something_else", json!(42))]);
        let out = evaluate_rules(&fields, &status_to("done"), &[rule]);
        assert_eq!(out.len(), 1, "absent field fails require -> one violation");
    }

    #[test]
    fn explicit_null_value_counts_as_absent() {
        let rule = rule_require(
            "reviewer-required",
            "in-progress",
            Condition {
                present: Some(true),
                ..cond("reviewer")
            },
        );
        let fields = fields_of(&[("reviewer", JsonValue::Null)]);
        let out = evaluate_rules(&fields, &status_to("in-progress"), &[rule]);
        assert_eq!(out.len(), 1, "explicit null is not present");
    }

    #[test]
    fn eq_matches_boolean_and_integer() {
        let bool_rule = rule_require(
            "tested",
            "done",
            Condition {
                eq: Some(toml::Value::Boolean(true)),
                ..cond("tested")
            },
        );
        let int_rule = rule_require(
            "level",
            "done",
            Condition {
                eq: Some(toml::Value::Integer(3)),
                ..cond("level")
            },
        );
        let fields = fields_of(&[("tested", json!(true)), ("level", json!(3))]);
        assert!(evaluate_rules(&fields, &status_to("done"), &[bool_rule]).is_empty());
        assert!(evaluate_rules(&fields, &status_to("done"), &[int_rule]).is_empty());
    }

    #[test]
    fn require_present_false_blocks_when_field_is_present() {
        let rule = rule_require(
            "no-reviewer-on-draft",
            "draft",
            Condition {
                present: Some(false),
                ..cond("reviewer")
            },
        );
        let fields = fields_of(&[("reviewer", json!("alice"))]);
        let out = evaluate_rules(&fields, &status_to("draft"), &[rule]);
        assert_eq!(out.len(), 1, "present=false violated when field exists");
    }

    #[test]
    fn require_present_false_allows_when_field_absent() {
        let rule = rule_require(
            "no-reviewer-on-draft",
            "draft",
            Condition {
                present: Some(false),
                ..cond("reviewer")
            },
        );
        let fields = fields_of(&[]);
        let out = evaluate_rules(&fields, &status_to("draft"), &[rule]);
        assert!(out.is_empty());
    }

    #[test]
    fn forbid_if_with_eq_blocks_when_value_matches() {
        let rule = WorkflowRule {
            code: "no-reopen-done".to_string(),
            on_transition_to: "todo".to_string(),
            require: None,
            require_all: None,
            forbid_if: Some(Condition {
                eq: Some(toml::Value::String("done".to_string())),
                ..cond("status")
            }),
            message: "cannot reopen a done ticket".to_string(),
            severity: Severity::Error,
        };
        let fields = fields_of(&[("status", json!("done"))]);
        assert_eq!(
            evaluate_rules(&fields, &status_to("todo"), std::slice::from_ref(&rule)).len(),
            1
        );
        let other = fields_of(&[("status", json!("cancelled"))]);
        assert!(evaluate_rules(&other, &status_to("todo"), &[rule]).is_empty());
    }

    #[test]
    fn warn_severity_is_preserved_on_violation() {
        let rule = WorkflowRule {
            code: "SOFT_GATE".to_string(),
            on_transition_to: "done".to_string(),
            require: Some(Condition {
                present: Some(true),
                ..cond("reviewer")
            }),
            require_all: None,
            forbid_if: None,
            message: "reviewer recommended".to_string(),
            severity: Severity::Warn,
        };
        let out = evaluate_rules(&fields_of(&[]), &status_to("done"), &[rule]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].severity, Severity::Warn);
    }

    #[test]
    fn condition_without_field_never_holds_for_rules() {
        let rule = rule_require(
            "status-only-cond",
            "done",
            Condition {
                status: Some("done".to_string()),
                ..Default::default()
            },
        );
        let fields = fields_of(&[("status", json!("done"))]);
        let out = evaluate_rules(&fields, &status_to("done"), &[rule]);
        assert_eq!(
            out.len(),
            1,
            "automation-only status condition fails require"
        );
    }

    #[test]
    fn evaluate_rules_never_panics_on_arbitrary_field_maps() {
        let rules = vec![
            rule_require(
                "needs-reviewer",
                "done",
                Condition {
                    present: Some(true),
                    ..cond("reviewer")
                },
            ),
            WorkflowRule {
                code: "allowlist".to_string(),
                on_transition_to: "in-progress".to_string(),
                require: Some(Condition {
                    one_of: Some(vec![
                        toml::Value::String("alice".to_string()),
                        toml::Value::Boolean(true),
                        toml::Value::Integer(1),
                    ]),
                    ..cond("reviewer")
                }),
                require_all: None,
                forbid_if: None,
                message: "bad reviewer".to_string(),
                severity: Severity::Error,
            },
            WorkflowRule {
                code: "forbid-merged".to_string(),
                on_transition_to: "cancelled".to_string(),
                require: None,
                require_all: None,
                forbid_if: Some(Condition {
                    present: Some(true),
                    ..cond("merged_at")
                }),
                message: "merged".to_string(),
                severity: Severity::Error,
            },
        ];

        let values = [
            JsonValue::Null,
            json!(true),
            json!(false),
            json!(0),
            json!(42),
            json!(""),
            json!("alice"),
            json!("DONE"),
            json!([1, 2]),
            json!({"k": "v"}),
        ];
        let names = [
            "status",
            "assignee",
            "reviewer",
            "tested",
            "level",
            "merged_at",
            "nonexistent",
        ];
        let changes = [
            status_to("done"),
            status_to("in-progress"),
            status_to("cancelled"),
            ProposedChange::FieldSet {
                name: "assignee".to_string(),
                value: json!("bob"),
            },
        ];

        for name in names {
            for value in &values {
                let fields = fields_of(&[(name, value.clone())]);
                for change in &changes {
                    let _ = evaluate_rules(&fields, change, &rules);
                }
            }
        }

        let mut many = fields_of(&[]);
        for (i, value) in values.iter().enumerate() {
            many.insert(format!("field_{i}"), value.clone());
        }
        for change in &changes {
            let _ = evaluate_rules(&many, change, &rules);
        }
    }

    #[test]
    fn zero_violation_path_returns_empty_vec_without_allocation() {
        // An empty `Vec` does not allocate until first push; assert capacity 0
        // to document the zero-allocation guarantee on the clean path.
        let fields = fields_of(&[("reviewer", json!("alice"))]);
        let rule = rule_require(
            "reviewer-required",
            "in-progress",
            Condition {
                present: Some(true),
                ..cond("reviewer")
            },
        );
        let out = evaluate_rules(&fields, &status_to("in-progress"), &[rule]);
        assert!(out.is_empty());
        assert_eq!(
            out.capacity(),
            0,
            "no heap allocation on the zero-violation path"
        );
    }
}
