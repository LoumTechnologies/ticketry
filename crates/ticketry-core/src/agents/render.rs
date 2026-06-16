use std::path::Path;

use crate::config::{
    Action, Automation, BodyRule, FieldType, RelationDirection, Severity, TicketTypeConfig,
    Trigger, WorkflowRule,
};
use crate::templates;

/// Append the Markdown subsection for one ticket type to `out`.
pub(super) fn render_type(out: &mut String, tt: &TicketTypeConfig, repo_root: Option<&Path>) {
    // Heading: ### Epic (`epic-N`)
    let title = capitalise(&tt.name);
    out.push_str(&format!("### {} (`{}-N`)\n", title, tt.prefix));

    // Fields — split into required and optional, sorted by name within each.
    let mut required_fields: Vec<_> = tt.fields.iter().filter(|f| f.required).collect();
    let mut optional_fields: Vec<_> = tt.fields.iter().filter(|f| !f.required).collect();
    required_fields.sort_by(|a, b| a.name.cmp(&b.name));
    optional_fields.sort_by(|a, b| a.name.cmp(&b.name));

    if !required_fields.is_empty() {
        let descs: Vec<String> = required_fields.iter().map(|f| describe_field(f)).collect();
        out.push_str(&format!("**Required fields:** {}\n", descs.join(", ")));
    }

    if !optional_fields.is_empty() {
        let names: Vec<&str> = optional_fields.iter().map(|f| f.name.as_str()).collect();
        out.push_str(&format!("**Optional fields:** {}\n", names.join(", ")));
    }

    if required_fields.is_empty() && optional_fields.is_empty() {
        out.push_str("**Fields:** none\n");
    }

    // Allowed children / parents
    if !tt.allowed_children.is_empty() {
        let mut children = tt.allowed_children.clone();
        children.sort();
        // List what IS allowed; note what is NOT (the type itself if it would be recursive)
        let not_self: Vec<&str> = if children.contains(&tt.name) {
            vec![]
        } else {
            // If the type itself isn't in the list, mention it as excluded if there are other
            // types configured — but we don't have the full type list here. Keep it simple:
            // just list the allowed ones.
            vec![]
        };
        let list = children.join(", ");
        if not_self.is_empty() {
            out.push_str(&format!("**Allowed children:** {}\n", list));
        } else {
            let excl = not_self.join(", ");
            out.push_str(&format!("**Allowed children:** {} — not {}\n", list, excl));
        }
    }

    if !tt.allowed_parents.is_empty() {
        let mut parents = tt.allowed_parents.clone();
        parents.sort();
        out.push_str(&format!("**Allowed parents:** {}\n", parents.join(", ")));
    }

    // Relations
    if !tt.relations.is_empty() {
        let mut relations = tt.relations.clone();
        relations.sort_by(|a, b| a.name.cmp(&b.name));

        let descs: Vec<String> = relations
            .iter()
            .map(|r| {
                let mut targets = r.target_types.clone();
                targets.sort();
                let dir = match r.direction {
                    RelationDirection::ManyToMany => "many-to-many",
                };
                format!("{} → {} ({})", r.name, targets.join(", "), dir)
            })
            .collect();
        out.push_str(&format!("**Relations:** {}\n", descs.join("; ")));
    }

    if !tt.body_rules.is_empty() {
        let mut rules = tt.body_rules.clone();
        rules.sort_by(|a, b| a.heading.cmp(&b.heading));
        let descs: Vec<String> = rules.iter().map(describe_body_rule).collect();
        out.push_str(&format!(
            "**Required body sections:** {}\n",
            descs.join(", ")
        ));
    }

    if let Some(root) = repo_root {
        if let Some(template) = templates::load_body_template(root, Some(&tt.name)) {
            out.push_str("**Body template:**\n```markdown\n");
            out.push_str(template.trim_end());
            out.push_str("\n```\n");
        }
    }

    out.push('\n');
}

/// Produce a human-readable description of a body heading rule.
///
/// Example: `Goals (h2, error)`
fn describe_body_rule(rule: &BodyRule) -> String {
    let severity = match rule.severity {
        Severity::Error => "error",
        Severity::Warn => "warning",
    };
    format!("{} (h{}, {})", rule.heading, rule.level, severity)
}

/// Append the Markdown list item for one workflow rule to `out`.
pub(super) fn render_rule(out: &mut String, rule: &WorkflowRule) {
    let severity_str = match rule.severity {
        Severity::Error => "error",
        Severity::Warn => "warning",
    };
    out.push_str(&format!(
        "- `{}` ({}): {}\n",
        rule.code, severity_str, rule.message
    ));
}

/// Append the Markdown list item for one automation to `out`.
pub(super) fn render_automation(out: &mut String, automation: &Automation) {
    let when_desc = describe_trigger(&automation.when);
    let then_desc = describe_action(&automation.then);

    if let Some(ref condition) = automation.condition {
        out.push_str(&format!(
            "- `{}`: When {} (if {}) → {}\n",
            automation.code,
            when_desc,
            describe_condition(condition),
            then_desc
        ));
    } else {
        out.push_str(&format!(
            "- `{}`: When {} → {}\n",
            automation.code, when_desc, then_desc
        ));
    }
}

/// Produce a human-readable description of a trigger.
fn describe_trigger(trigger: &Trigger) -> String {
    match trigger {
        Trigger::StatusBecomes { status_becomes } => format!("status becomes `{}`", status_becomes),
        Trigger::FieldBecomes { field, becomes: _ } => {
            format!("field `{}` is set", field)
        }
        Trigger::FieldBecomesPresent {
            field,
            becomes_present: true,
        } => {
            format!("field `{}` becomes present", field)
        }
        Trigger::FieldBecomesPresent {
            field,
            becomes_present: false,
        } => {
            format!("field `{}` becomes absent", field)
        }
    }
}

/// Produce a human-readable description of a condition.
fn describe_condition(condition: &crate::config::Condition) -> String {
    if let Some(ref status) = condition.status {
        return format!("status is `{}`", status);
    }

    if let Some(ref field) = condition.field {
        if condition.present == Some(true) {
            return format!("`{}` is present", field);
        }
        if condition.present == Some(false) {
            return format!("`{}` is absent", field);
        }
        if let Some(ref eq) = condition.eq {
            return format!("`{}` equals {}", field, eq);
        }
        if let Some(ref one_of) = condition.one_of {
            let values: Vec<String> = one_of.iter().map(|v| v.to_string()).collect();
            return format!("`{}` is one of: {}", field, values.join(", "));
        }
    }

    "condition".to_string()
}

/// Produce a human-readable description of an action.
fn describe_action(action: &Action) -> String {
    match action {
        Action::SetStatus {
            on,
            relation: _,
            set_status,
        } => {
            let target_desc = match on {
                crate::config::Target::Current => "set status to".to_string(),
                crate::config::Target::Parent => "set parent status to".to_string(),
                crate::config::Target::Dependents => "set dependent statuses to".to_string(),
                crate::config::Target::RelationSources => "set related status to".to_string(),
            };
            format!("{} `{}`", target_desc, set_status)
        }
        Action::SetField {
            on,
            relation: _,
            set_field,
            value,
        } => {
            let target_desc = match on {
                crate::config::Target::Current => "set".to_string(),
                crate::config::Target::Parent => "set parent".to_string(),
                crate::config::Target::Dependents => "set dependents".to_string(),
                crate::config::Target::RelationSources => "set related".to_string(),
            };
            format!("{} `{}` to {}", target_desc, set_field, value)
        }
    }
}

/// Produce a human-readable description of a field's type and constraints.
///
/// Examples:
/// - `owner (string)`
/// - `component (one of: api, ui, infra)`
/// - `ref (string, pattern: ^[A-Z]+-[0-9]+$)`
fn describe_field(field: &crate::config::FieldConfig) -> String {
    let type_label = match field.field_type {
        FieldType::String => "string",
        FieldType::Boolean => "boolean",
        FieldType::Integer => "integer",
        FieldType::Date => "date",
        FieldType::Enum => "enum",
        FieldType::List => "list",
    };

    if !field.allowed_values.is_empty() {
        let values = field.allowed_values.join(", ");
        return format!("{} (one of: {})", field.name, values);
    }

    if let Some(ref pat) = field.pattern {
        return format!("{} ({}, pattern: {})", field.name, type_label, pat);
    }

    format!("{} ({})", field.name, type_label)
}

/// Capitalise the first character of a string.
fn capitalise(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().to_string() + chars.as_str(),
    }
}
