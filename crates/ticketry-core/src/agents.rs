//! Render a deterministic Markdown section describing the repo's configured
//! ticket types, field schemas, hierarchy rules, and relations.
//!
//! The output is byte-for-byte stable across invocations for the same config:
//! types are sorted by name, fields by name, relations by name.
//! No timestamps or runtime nondeterminism is included.

use std::path::Path;

use crate::config::{
    Action, Automation, BodyRule, Config, FieldType, RelationDirection, Severity, TicketTypeConfig,
    Trigger, WorkflowRule,
};
use crate::templates;

/// Sentinel markers used to delimit the generated section in a file.
pub const SECTION_START: &str = "<!-- ticketry:agents:start -->";
pub const SECTION_END: &str = "<!-- ticketry:agents:end -->";

/// Render the full Markdown section for the given `config`.
///
/// When no `[[ticket_types]]` are configured, returns a short note describing
/// the default single-`task`-type behavior. Otherwise, returns one subsection
/// per configured type, sorted alphabetically by name.
///
/// Also includes sections for workflow rules and automations (sorted by code).
pub fn render_agents_section(config: &Config, repo_root: Option<&Path>) -> String {
    let mut out = String::new();

    out.push_str("## Ticket Types\n\n");

    if config.ticket_types.is_empty() {
        out.push_str(
            "No `[[ticket_types]]` are configured in `.ticketry.toml`. \
             Ticketry uses a single implicit ticket type (`task`) with the \
             prefix `",
        );
        out.push_str(&config.ticket.id_prefix);
        out.push_str(
            "`. All tickets share the same field schema (no per-type \
             restrictions). To define custom types with hierarchy rules, \
             relations, and field schemas, add `[[ticket_types]]` entries to \
             `.ticketry.toml`.\n",
        );
    } else {
        let mut types: Vec<&TicketTypeConfig> = config.ticket_types.iter().collect();
        types.sort_by(|a, b| a.name.cmp(&b.name));

        for tt in types {
            render_type(&mut out, tt, repo_root);
        }
    }

    // Add workflow rules section
    out.push_str("\n## Workflow Rules\n\n");
    if config.workflow.rules.is_empty() {
        out.push_str("No workflow rules are configured.\n");
    } else {
        let mut rules = config.workflow.rules.clone();
        rules.sort_by(|a, b| a.code.cmp(&b.code));
        for rule in rules {
            render_rule(&mut out, &rule);
        }
    }

    // Add automations section
    out.push_str("\n## Automations\n\n");
    if config.workflow.automations.is_empty() {
        out.push_str("No automations are configured.\n");
    } else {
        let mut automations = config.workflow.automations.clone();
        automations.sort_by(|a, b| a.code.cmp(&b.code));
        for automation in automations {
            render_automation(&mut out, &automation);
        }
    }

    out
}

/// Append the Markdown subsection for one ticket type to `out`.
fn render_type(out: &mut String, tt: &TicketTypeConfig, repo_root: Option<&Path>) {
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
fn render_rule(out: &mut String, rule: &WorkflowRule) {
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
fn render_automation(out: &mut String, automation: &Automation) {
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

/// Extract the generated section body from `content` (text between sentinel markers).
///
/// Returns `None` when either marker is missing or `end` appears before `start`.
pub fn extract_section_body(content: &str) -> Option<String> {
    let start_idx = content.find(SECTION_START)?;
    let after_start = start_idx + SECTION_START.len();
    let body_start = if content[after_start..].starts_with('\n') {
        after_start + 1
    } else {
        after_start
    };
    let end_rel = content[body_start..].find(SECTION_END)?;
    let body = &content[body_start..body_start + end_rel];
    Some(body.trim_end().to_string())
}

/// Default files checked by `ticketry agents --check`.
pub const DEFAULT_CHECK_FILES: &[&str] = &["AGENTS.md", "WORKFLOW.md"];

/// Compare delimited agent sections in `candidate_files` against the current config.
///
/// Returns paths (relative to `repo_root`) whose committed section body differs
/// from freshly rendered output. Files without sentinel markers are skipped.
pub fn find_stale_agent_sections(
    repo_root: &Path,
    config: &Config,
    candidate_files: &[&str],
) -> Vec<String> {
    let current = render_agents_section(config, Some(repo_root));
    let current_body = current.trim_end();

    let mut stale = Vec::new();
    for name in candidate_files {
        let path = repo_root.join(name);
        if !path.is_file() {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        if !content.contains(SECTION_START) {
            continue;
        }
        let Some(committed) = extract_section_body(&content) else {
            continue;
        };
        if committed != current_body {
            stale.push(name.to_string());
        }
    }
    stale
}

/// Insert or replace the `ticketry:agents` section inside `existing_file_content`.
///
/// If the sentinel markers are found, the content between them (inclusive) is
/// replaced. Otherwise the section is appended at the end of the file.
///
/// The section is always wrapped with the sentinel markers so subsequent calls
/// are idempotent.
pub fn upsert_section(existing_file_content: &str, section_body: &str) -> String {
    let wrapped = format!(
        "{}\n{}\n{}",
        SECTION_START,
        section_body.trim_end(),
        SECTION_END
    );

    if let (Some(start), Some(end)) = (
        existing_file_content.find(SECTION_START),
        existing_file_content.find(SECTION_END),
    ) {
        let end_of_marker = end + SECTION_END.len();
        let mut result = String::with_capacity(existing_file_content.len() + wrapped.len());
        result.push_str(&existing_file_content[..start]);
        result.push_str(&wrapped);
        result.push_str(&existing_file_content[end_of_marker..]);
        result
    } else {
        // Append: ensure a trailing newline before the section.
        let mut result = existing_file_content.to_string();
        if !result.is_empty() && !result.ends_with('\n') {
            result.push('\n');
        }
        if !result.is_empty() && !result.ends_with("\n\n") {
            result.push('\n');
        }
        result.push_str(&wrapped);
        result.push('\n');
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{
        Action, Automation, BodyRule, BodyRuleType, Condition, Config, FieldConfig, FieldType,
        RelationConfig, RelationDirection, Severity, StatusConfig, Target, TicketConfig,
        TicketTypeConfig, Trigger, WorkflowConfig, WorkflowRule,
    };

    fn minimal_config() -> Config {
        Config {
            statuses: StatusConfig {
                list: vec!["todo".into(), "done".into()],
                default: "todo".into(),
                terminal: vec![],
            },
            ticket: TicketConfig::default(),
            ticket_types: vec![],
            workflow: Default::default(),
        }
    }

    #[test]
    fn empty_config_produces_default_note() {
        let cfg = minimal_config();
        let output = render_agents_section(&cfg, None);
        assert!(output.contains("No `[[ticket_types]]`"));
        assert!(output.contains("task")); // id_prefix default
                                          // No subsections
        assert!(!output.contains("###"));
    }

    #[test]
    fn single_type_renders_subsection() {
        let mut cfg = minimal_config();
        cfg.ticket_types = vec![TicketTypeConfig {
            name: "task".into(),
            prefix: "task".into(),
            allowed_children: vec![],
            allowed_parents: vec![],
            relations: vec![],
            fields: vec![
                FieldConfig {
                    name: "estimate".into(),
                    field_type: FieldType::Integer,
                    required: false,
                    description: None,
                    allowed_values: vec![],
                    pattern: None,
                },
                FieldConfig {
                    name: "owner".into(),
                    field_type: FieldType::String,
                    required: true,
                    description: None,
                    allowed_values: vec![],
                    pattern: None,
                },
            ],
            body_rules: vec![],
        }];

        let output = render_agents_section(&cfg, None);
        assert!(output.contains("### Task (`task-N`)"));
        assert!(output.contains("**Required fields:** owner (string)"));
        assert!(output.contains("**Optional fields:** estimate"));
    }

    #[test]
    fn multi_type_config_renders_sorted_subsections() {
        let mut cfg = minimal_config();
        cfg.ticket_types = vec![
            TicketTypeConfig {
                name: "task".into(),
                prefix: "task".into(),
                allowed_children: vec![],
                allowed_parents: vec!["epic".into()],
                relations: vec![],
                fields: vec![],
                body_rules: vec![],
            },
            TicketTypeConfig {
                name: "epic".into(),
                prefix: "epic".into(),
                allowed_children: vec!["task".into(), "story".into()],
                allowed_parents: vec![],
                relations: vec![RelationConfig {
                    name: "contains".into(),
                    target_types: vec!["task".into(), "story".into()],
                    direction: RelationDirection::ManyToMany,
                }],
                fields: vec![
                    FieldConfig {
                        name: "component".into(),
                        field_type: FieldType::Enum,
                        required: true,
                        description: None,
                        allowed_values: vec!["api".into(), "ui".into(), "infra".into()],
                        pattern: None,
                    },
                    FieldConfig {
                        name: "owner".into(),
                        field_type: FieldType::String,
                        required: true,
                        description: None,
                        allowed_values: vec![],
                        pattern: None,
                    },
                    FieldConfig {
                        name: "priority".into(),
                        field_type: FieldType::String,
                        required: false,
                        description: None,
                        allowed_values: vec![],
                        pattern: None,
                    },
                ],
                body_rules: vec![],
            },
        ];

        let output = render_agents_section(&cfg, None);

        // Types sorted alphabetically: epic before task.
        let epic_pos = output.find("### Epic").expect("epic section missing");
        let task_pos = output.find("### Task").expect("task section missing");
        assert!(epic_pos < task_pos, "epic should appear before task");

        // Epic fields: required sorted, then optional.
        assert!(output
            .contains("**Required fields:** component (one of: api, ui, infra), owner (string)"));
        assert!(output.contains("**Optional fields:** priority"));

        // Allowed children sorted.
        assert!(output.contains("**Allowed children:** story, task"));

        // Relations.
        assert!(output.contains("**Relations:** contains → story, task (many-to-many)"));

        // Task allowed parents.
        assert!(output.contains("**Allowed parents:** epic"));
    }

    #[test]
    fn output_is_deterministic() {
        let mut cfg = minimal_config();
        cfg.ticket_types = vec![TicketTypeConfig {
            name: "bug".into(),
            prefix: "bug".into(),
            allowed_children: vec![],
            allowed_parents: vec![],
            relations: vec![],
            fields: vec![FieldConfig {
                name: "severity".into(),
                field_type: FieldType::Enum,
                required: true,
                description: None,
                allowed_values: vec!["low".into(), "high".into()],
                pattern: None,
            }],
            body_rules: vec![],
        }];

        let first = render_agents_section(&cfg, None);
        let second = render_agents_section(&cfg, None);
        assert_eq!(first, second, "output must be byte-for-byte identical");
    }

    #[test]
    fn extract_section_body_returns_none_without_markers() {
        assert!(extract_section_body("# No markers here\n").is_none());
    }

    #[test]
    fn extract_section_body_returns_content_between_markers() {
        let content = format!(
            "# File\n\n{}\n## Ticket Types\n\nhello\n{}\n",
            SECTION_START, SECTION_END
        );
        assert_eq!(
            extract_section_body(&content).as_deref(),
            Some("## Ticket Types\n\nhello")
        );
    }

    #[test]
    fn find_stale_sections_skips_files_without_markers() {
        let dir = std::env::temp_dir().join(format!(
            "ticketry-agents-check-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("AGENTS.md"), "# Custom agents doc\n").unwrap();

        let cfg = minimal_config();
        let stale = find_stale_agent_sections(&dir, &cfg, &["AGENTS.md"]);
        assert!(stale.is_empty());

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn find_stale_sections_detects_outdated_content() {
        let dir = std::env::temp_dir().join(format!(
            "ticketry-agents-check-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let stale_body = "## Ticket Types\n\nold stale content\n";
        let content = upsert_section("# Agents\n\n", stale_body);
        std::fs::write(dir.join("AGENTS.md"), content).unwrap();

        let cfg = minimal_config();
        let stale = find_stale_agent_sections(&dir, &cfg, &["AGENTS.md"]);
        assert_eq!(stale, vec!["AGENTS.md".to_string()]);

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn find_stale_sections_is_empty_when_up_to_date() {
        let dir = std::env::temp_dir().join(format!(
            "ticketry-agents-check-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = minimal_config();
        let current = render_agents_section(&cfg, Some(&dir));
        let content = upsert_section("# Agents\n\n", &current);
        std::fs::write(dir.join("AGENTS.md"), content).unwrap();

        let stale = find_stale_agent_sections(&dir, &cfg, &["AGENTS.md"]);
        assert!(stale.is_empty());

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn upsert_appends_when_no_markers() {
        let existing = "# My file\n\nSome content.\n";
        let section = "## Ticket Types\n\nhello\n";
        let result = upsert_section(existing, section);
        assert!(result.starts_with("# My file"));
        assert!(result.contains(SECTION_START));
        assert!(result.contains("## Ticket Types"));
        assert!(result.contains(SECTION_END));
        // Markers should appear only once.
        assert_eq!(result.matches(SECTION_START).count(), 1);
    }

    #[test]
    fn upsert_replaces_existing_section() {
        let existing = format!(
            "# File\n\n{}\n## Ticket Types\n\nold content\n{}\n\nmore content\n",
            SECTION_START, SECTION_END
        );
        let section = "## Ticket Types\n\nnew content\n";
        let result = upsert_section(&existing, section);

        assert!(result.contains("new content"));
        assert!(!result.contains("old content"));
        assert!(result.contains("more content"));
        // Markers appear exactly once.
        assert_eq!(result.matches(SECTION_START).count(), 1);
        assert_eq!(result.matches(SECTION_END).count(), 1);
    }

    #[test]
    fn workflow_rules_and_automations_render_when_empty() {
        let cfg = minimal_config();
        let output = render_agents_section(&cfg, None);

        assert!(output.contains("## Workflow Rules"));
        assert!(output.contains("No workflow rules are configured."));
        assert!(output.contains("## Automations"));
        assert!(output.contains("No automations are configured."));
    }

    #[test]
    fn workflow_rules_render_sorted_by_code() {
        let mut cfg = minimal_config();
        cfg.workflow = WorkflowConfig {
            rules: vec![
                WorkflowRule {
                    code: "ZEBRA_RULE".into(),
                    on_transition_to: "merged".into(),
                    require: Some(Condition {
                        field: Some("reviewed_by".into()),
                        present: Some(true),
                        ..Default::default()
                    }),
                    require_all: None,
                    forbid_if: None,
                    message: "Must have review".into(),
                    severity: Severity::Error,
                },
                WorkflowRule {
                    code: "ALPHA_RULE".into(),
                    on_transition_to: "done".into(),
                    forbid_if: Some(Condition {
                        status: Some("blocked".into()),
                        ..Default::default()
                    }),
                    require: None,
                    require_all: None,
                    message: "Cannot complete blocked task".into(),
                    severity: Severity::Warn,
                },
            ],
            automations: vec![],
        };

        let output = render_agents_section(&cfg, None);

        // Rules section should exist and contain both rules
        assert!(output.contains("## Workflow Rules"));
        assert!(output.contains("- `ALPHA_RULE` (warning)"));
        assert!(output.contains("- `ZEBRA_RULE` (error)"));

        // ALPHA_RULE should appear before ZEBRA_RULE (sorted by code)
        let alpha_pos = output.find("ALPHA_RULE").expect("ALPHA_RULE missing");
        let zebra_pos = output.find("ZEBRA_RULE").expect("ZEBRA_RULE missing");
        assert!(alpha_pos < zebra_pos, "rules should be sorted by code");
    }

    #[test]
    fn automations_render_sorted_by_code() {
        let mut cfg = minimal_config();
        cfg.workflow = WorkflowConfig {
            rules: vec![],
            automations: vec![
                Automation {
                    code: "AUTO_CLOSE_PARENT".into(),
                    enabled: true,
                    when: Trigger::StatusBecomes {
                        status_becomes: "done".into(),
                    },
                    condition: None,
                    then: Action::SetStatus {
                        on: Target::Parent,
                        relation: None,
                        set_status: "done".into(),
                    },
                },
                Automation {
                    code: "AUTO_UNBLOCK".into(),
                    enabled: true,
                    when: Trigger::StatusBecomes {
                        status_becomes: "done".into(),
                    },
                    condition: None,
                    then: Action::SetStatus {
                        on: Target::Dependents,
                        relation: None,
                        set_status: "unblocked".into(),
                    },
                },
            ],
        };

        let output = render_agents_section(&cfg, None);

        // Automations section should exist
        assert!(output.contains("## Automations"));
        assert!(output.contains("- `AUTO_CLOSE_PARENT`"));
        assert!(output.contains("- `AUTO_UNBLOCK`"));
        assert!(output.contains("When status becomes `done`"));

        // AUTO_CLOSE_PARENT should appear before AUTO_UNBLOCK (sorted by code)
        let close_pos = output
            .find("AUTO_CLOSE_PARENT")
            .expect("AUTO_CLOSE_PARENT missing");
        let unblock_pos = output.find("AUTO_UNBLOCK").expect("AUTO_UNBLOCK missing");
        assert!(
            close_pos < unblock_pos,
            "automations should be sorted by code"
        );
    }

    #[test]
    fn body_rules_render_required_sections() {
        let mut cfg = minimal_config();
        cfg.ticket_types = vec![TicketTypeConfig {
            name: "epic".into(),
            prefix: "epic".into(),
            allowed_children: vec![],
            allowed_parents: vec![],
            relations: vec![],
            fields: vec![],
            body_rules: vec![
                BodyRule {
                    rule_type: BodyRuleType::RequiredHeading,
                    heading: "Success Criteria".into(),
                    level: 2,
                    severity: Severity::Error,
                },
                BodyRule {
                    rule_type: BodyRuleType::RequiredHeading,
                    heading: "Goals".into(),
                    level: 2,
                    severity: Severity::Warn,
                },
            ],
        }];

        let output = render_agents_section(&cfg, None);
        assert!(output.contains(
            "**Required body sections:** Goals (h2, warning), Success Criteria (h2, error)"
        ));
    }

    #[test]
    fn body_rules_omitted_when_empty() {
        let mut cfg = minimal_config();
        cfg.ticket_types = vec![TicketTypeConfig {
            name: "task".into(),
            prefix: "task".into(),
            allowed_children: vec![],
            allowed_parents: vec![],
            relations: vec![],
            fields: vec![],
            body_rules: vec![],
        }];

        let output = render_agents_section(&cfg, None);
        assert!(!output.contains("**Required body sections:**"));
    }

    #[test]
    fn body_template_renders_verbatim_in_fenced_block() {
        let dir = std::env::temp_dir().join(format!(
            "ticketry-agents-template-test-{}",
            uuid::Uuid::new_v4()
        ));
        let templates = dir.join(".ticketry/templates");
        std::fs::create_dir_all(&templates).unwrap();
        std::fs::write(
            templates.join("epic.md"),
            "## Goals\n\n## Non-Goals\n\n## Success Criteria\n",
        )
        .unwrap();

        let mut cfg = minimal_config();
        cfg.ticket_types = vec![TicketTypeConfig {
            name: "epic".into(),
            prefix: "epic".into(),
            allowed_children: vec![],
            allowed_parents: vec![],
            relations: vec![],
            fields: vec![],
            body_rules: vec![],
        }];

        let output = render_agents_section(&cfg, Some(&dir));
        assert!(output.contains(
            "**Body template:**\n```markdown\n## Goals\n\n## Non-Goals\n\n## Success Criteria\n```"
        ));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn body_template_omitted_when_file_missing() {
        let dir = std::env::temp_dir().join(format!(
            "ticketry-agents-template-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let mut cfg = minimal_config();
        cfg.ticket_types = vec![TicketTypeConfig {
            name: "epic".into(),
            prefix: "epic".into(),
            allowed_children: vec![],
            allowed_parents: vec![],
            relations: vec![],
            fields: vec![],
            body_rules: vec![],
        }];

        let output = render_agents_section(&cfg, Some(&dir));
        assert!(!output.contains("**Body template:**"));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn body_template_shows_placeholders_verbatim() {
        let dir = std::env::temp_dir().join(format!(
            "ticketry-agents-template-test-{}",
            uuid::Uuid::new_v4()
        ));
        let templates = dir.join(".ticketry/templates");
        std::fs::create_dir_all(&templates).unwrap();
        std::fs::write(
            templates.join("task.md"),
            "## {{title}}\n\nOwner: {{assignee}}\n",
        )
        .unwrap();

        let mut cfg = minimal_config();
        cfg.ticket_types = vec![TicketTypeConfig {
            name: "task".into(),
            prefix: "task".into(),
            allowed_children: vec![],
            allowed_parents: vec![],
            relations: vec![],
            fields: vec![],
            body_rules: vec![],
        }];

        let output = render_agents_section(&cfg, Some(&dir));
        assert!(output.contains("## {{title}}"));
        assert!(output.contains("Owner: {{assignee}}"));
        assert!(!output.contains("## My Title"));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn rules_and_automations_output_is_deterministic() {
        let mut cfg = minimal_config();
        cfg.workflow = WorkflowConfig {
            rules: vec![WorkflowRule {
                code: "TEST_RULE".into(),
                on_transition_to: "done".into(),
                require: Some(Condition {
                    field: Some("owner".into()),
                    present: Some(true),
                    ..Default::default()
                }),
                require_all: None,
                forbid_if: None,
                message: "Owner required".into(),
                severity: Severity::Error,
            }],
            automations: vec![Automation {
                code: "TEST_AUTO".into(),
                enabled: true,
                when: Trigger::StatusBecomes {
                    status_becomes: "done".into(),
                },
                condition: None,
                then: Action::SetStatus {
                    on: Target::Parent,
                    relation: None,
                    set_status: "done".into(),
                },
            }],
        };

        let first = render_agents_section(&cfg, None);
        let second = render_agents_section(&cfg, None);
        assert_eq!(first, second, "output must be byte-for-byte identical");
    }
}
