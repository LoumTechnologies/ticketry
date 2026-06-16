use super::*;
use crate::error::{Error, Result};

    const MINIMAL: &str = r#"
[statuses]
list = ["todo", "done"]
default = "todo"
"#;

    fn with_types(types: &str) -> String {
        format!("{MINIMAL}{types}")
    }

    #[test]
    fn empty_config_is_backward_compatible() {
        // No [[ticket_types]] → parses fine and yields an empty list.
        let cfg: Config = toml::from_str(MINIMAL).expect("minimal config should parse");
        assert!(cfg.ticket_types.is_empty());
        assert_eq!(cfg.ticket.doc_prefix, "doc");
        assert_eq!(cfg.ticket.decision_prefix, "decision");
    }

    #[test]
    fn sample_config_parses_into_ticket_types() {
        let toml_src = with_types(
            r#"
[[ticket_types]]
name = "epic"
prefix = "epic"
allowed_children = ["task", "bug"]

  [[ticket_types.relations]]
  name = "contains"
  target_types = ["task"]

  [[ticket_types.fields]]
  name = "priority"
  type = "enum"
  required = true
  allowed_values = ["low", "high"]

[[ticket_types]]
name = "task"
prefix = "task"

  [[ticket_types.fields]]
  name = "estimate"
  type = "integer"

  [[ticket_types.fields]]
  name = "ref"
  type = "string"
  pattern = "^[A-Z]+-[0-9]+$"
"#,
        );

        let cfg: Config = toml::from_str(&toml_src).expect("sample config should parse");
        assert_eq!(cfg.ticket_types.len(), 2);

        let epic = &cfg.ticket_types[0];
        assert_eq!(epic.name, "epic");
        assert_eq!(epic.prefix, "epic");
        assert_eq!(epic.allowed_children, ["task", "bug"]);
        assert_eq!(epic.relations.len(), 1);
        assert_eq!(epic.relations[0].name, "contains");
        assert_eq!(epic.relations[0].direction, RelationDirection::ManyToMany);
        assert_eq!(epic.fields[0].field_type, FieldType::Enum);
        assert!(epic.fields[0].required);
        assert_eq!(epic.fields[0].allowed_values, ["low", "high"]);

        let task = &cfg.ticket_types[1];
        assert!(task.allowed_children.is_empty());
        assert!(task.relations.is_empty());
        assert_eq!(task.fields[0].field_type, FieldType::Integer);
        assert_eq!(task.fields[1].pattern.as_deref(), Some("^[A-Z]+-[0-9]+$"));
    }

    #[test]
    fn body_rules_parse_warning_alias_and_default_error() {
        let toml_src = with_types(
            r#"
[[ticket_types]]
name = "task"
prefix = "task"

  [[ticket_types.body_rules]]
  type = "required_heading"
  heading = "Goals"
  level = 2

  [[ticket_types.body_rules]]
  type = "required_heading"
  heading = "Risks"
  level = 3
  severity = "warning"
"#,
        );

        let cfg: Config = toml::from_str(&toml_src).expect("body rules should parse");
        let rules = &cfg.ticket_types[0].body_rules;

        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].rule_type, BodyRuleType::RequiredHeading);
        assert_eq!(rules[0].heading, "Goals");
        assert_eq!(rules[0].level, 2);
        assert_eq!(rules[0].severity, Severity::Error);
        assert_eq!(rules[1].heading, "Risks");
        assert_eq!(rules[1].level, 3);
        assert_eq!(rules[1].severity, Severity::Warn);
    }

    #[test]
    fn unknown_field_type_errors_at_load_time() {
        let toml_src = with_types(
            r#"
[[ticket_types]]
name = "task"
prefix = "task"

  [[ticket_types.fields]]
  name = "weird"
  type = "float"
"#,
        );
        let result: std::result::Result<Config, _> = toml::from_str(&toml_src);
        assert!(
            result.is_err(),
            "unknown field type `float` must be rejected"
        );
    }

    #[test]
    fn unknown_key_errors_at_load_time() {
        // deny_unknown_fields guards against typos / stale schema keys.
        let toml_src = with_types(
            r#"
[[ticket_types]]
name = "task"
prefix = "task"
allowd_children = ["bug"]
"#,
        );
        let result: std::result::Result<Config, _> = toml::from_str(&toml_src);
        assert!(result.is_err(), "unknown key `allowd_children` must error");
    }

    /// Parse a full config from a TOML string and run load-time validation,
    /// mirroring what `Config::load` does after reading the file.
    fn parse(toml_src: &str) -> Result<Config> {
        let config: Config = toml::from_str(toml_src)?;
        config.validate()?;
        Ok(config)
    }

    const BASE: &str = r#"
[statuses]
list = ["todo", "in-progress", "done", "cancelled"]
default = "todo"
"#;

    #[test]
    fn parses_all_three_rule_shapes() {
        let toml_src = format!(
            "{BASE}{}",
            r#"
# 1. Transition guard
[[workflow.rules]]
code = "reviewer-required"
on_transition_to = "in-progress"
message = "Pick a reviewer from the allowlist first."
require = { field = "reviewer", one_of = ["alice", "bob"] }

# 2. Field precondition (AND)
[[workflow.rules]]
code = "tested-before-merge"
on_transition_to = "done"
message = "Mark the ticket tested and reviewed before merging."
require_all = [
    { field = "tested", eq = true },
    { field = "reviewer", present = true },
]

# 3. Permanent state guard
[[workflow.rules]]
code = "no-cancel-after-merge"
on_transition_to = "cancelled"
severity = "error"
message = "Merged work cannot be cancelled."
forbid_if = { field = "merged_at", present = true }
"#
        );

        let config = parse(&toml_src).expect("valid config should parse");
        let rules = &config.workflow.rules;
        assert_eq!(rules.len(), 3);

        assert_eq!(rules[0].code, "reviewer-required");
        assert!(rules[0].require.is_some());
        assert_eq!(rules[0].severity, Severity::Error);

        assert_eq!(rules[1].require_all.as_ref().unwrap().len(), 2);

        assert!(rules[2].forbid_if.is_some());
        assert_eq!(rules[2].severity, Severity::Error);
    }

    #[test]
    fn rejects_multiple_condition_slots() {
        let toml_src = format!(
            "{BASE}{}",
            r#"
[[workflow.rules]]
code = "conflicting"
on_transition_to = "done"
message = "boom"
require = { field = "tested", eq = true }
forbid_if = { field = "merged_at", present = true }
"#
        );

        let err = parse(&toml_src).expect_err("conflicting condition slots must error");
        assert!(matches!(err, Error::Config(_)), "got: {err:?}");
    }

    #[test]
    fn rejects_missing_condition_slot() {
        let toml_src = format!(
            "{BASE}{}",
            r#"
[[workflow.rules]]
code = "empty"
on_transition_to = "done"
message = "no condition set"
"#
        );

        let err = parse(&toml_src).expect_err("rule with no condition must error");
        assert!(matches!(err, Error::Config(_)), "got: {err:?}");
    }

    #[test]
    fn rejects_unknown_field_in_rule() {
        let toml_src = format!(
            "{BASE}{}",
            r#"
[[workflow.rules]]
code = "typo"
on_transition_to = "done"
message = "has a typo'd key"
require = { field = "tested", eq = true }
requrie_all = []
"#
        );

        let err = parse(&toml_src).expect_err("unknown field must error");
        assert!(matches!(err, Error::Toml(_)), "got: {err:?}");
    }

    #[test]
    fn workflow_table_is_optional() {
        let config = parse(BASE).expect("config without [workflow] should parse");
        assert!(config.workflow.rules.is_empty());
    }

mod workflow_tests {
    use super::*;

    /// Parse a `[workflow]` fragment as part of a full config.
    fn parse(toml_str: &str) -> std::result::Result<Config, toml::de::Error> {
        let base = "[statuses]\nlist = [\"todo\", \"done\"]\ndefault = \"todo\"\n\n";
        toml::from_str(&format!("{base}{toml_str}"))
    }

    #[test]
    fn parses_enabled_flag_on_automation() {
        let cfg = parse(
            r#"
            [[workflow.automations]]
            code = "off-by-default"
            enabled = false
            when = { status_becomes = "done" }
            then = { set_status = "archived" }
            "#,
        )
        .expect("enabled flag should parse");
        assert!(!cfg.workflow.automations[0].enabled);
    }

    #[test]
    fn automation_enabled_defaults_true() {
        let cfg = parse(
            r#"
            [[workflow.automations]]
            code = "on-by-default"
            when = { status_becomes = "done" }
            then = { set_status = "archived" }
            "#,
        )
        .expect("automation without enabled should parse");
        assert!(cfg.workflow.automations[0].enabled);
    }

    #[test]
    fn default_automations_toml_parses() {
        let cfg = parse(DEFAULT_AUTOMATIONS_TOML).expect("default automations should parse");
        assert_eq!(cfg.workflow.automations.len(), 3);
        assert_eq!(cfg.workflow.automations[0].code, "auto-close-parent");
        assert_eq!(cfg.workflow.automations[1].code, "auto-close-milestone");
        assert_eq!(cfg.workflow.automations[2].code, "unblock-dependents");
    }

    #[test]
    fn parses_sample_automations() {
        let cfg = parse(
            r#"
            [[workflow.automations]]
            code = "auto-close-parent"
            when = { status_becomes = "done" }
            then = { on = "parent", set_status = "done" }

            [[workflow.automations]]
            code = "field-trigger"
            when = { field = "priority", becomes = "p0" }
            condition = { status = "todo" }
            then = { set_status = "in-progress" }
            "#,
        )
        .expect("sample automations should parse");

        let autos = &cfg.workflow.automations;
        assert_eq!(autos.len(), 2);
        assert_eq!(autos[0].code, "auto-close-parent");
        assert_eq!(
            autos[0].when,
            Trigger::StatusBecomes {
                status_becomes: "done".into()
            }
        );
        assert!(autos[0].condition.is_none());
        assert_eq!(
            autos[1].condition,
            Some(Condition {
                status: Some("todo".into()),
                ..Default::default()
            })
        );
    }

    #[test]
    fn parses_every_on_target() {
        let cfg = parse(
            r#"
            [[workflow.automations]]
            code = "current"
            when = { status_becomes = "done" }
            then = { set_status = "archived" }

            [[workflow.automations]]
            code = "parent"
            when = { status_becomes = "done" }
            then = { on = "parent", set_status = "done" }

            [[workflow.automations]]
            code = "dependents"
            when = { status_becomes = "done" }
            then = { on = "dependents", set_status = "todo" }

            [[workflow.automations]]
            code = "relation"
            when = { status_becomes = "done" }
            then = { on = "relation_sources", relation = "contains", set_status = "done" }
            "#,
        )
        .expect("all on-targets should parse");

        let targets: Vec<Target> = cfg
            .workflow
            .automations
            .iter()
            .map(|a| match &a.then {
                Action::SetStatus { on, .. } => *on,
                Action::SetField { on, .. } => *on,
            })
            .collect();
        assert_eq!(
            targets,
            vec![
                Target::Current,
                Target::Parent,
                Target::Dependents,
                Target::RelationSources,
            ]
        );
    }

    #[test]
    fn parses_field_present_trigger_and_set_field_action() {
        let cfg = parse(
            r#"
            [[workflow.automations]]
            code = "stamp-owner"
            when = { field = "assignee", becomes_present = true }
            then = { set_field = "triaged", value = true }
            "#,
        )
        .expect("becomes_present trigger and set_field action should parse");

        let auto = &cfg.workflow.automations[0];
        assert_eq!(
            auto.when,
            Trigger::FieldBecomesPresent {
                field: "assignee".into(),
                becomes_present: true,
            }
        );
        assert!(matches!(auto.then, Action::SetField { .. }));
    }

    #[test]
    fn unknown_field_is_rejected() {
        let err = parse(
            r#"
            [[workflow.automations]]
            code = "bad"
            when = { status_becomes = "done" }
            then = { set_status = "done" }
            oops = "unexpected"
            "#,
        )
        .expect_err("unknown automation field must be rejected at load time");
        assert!(err.to_string().contains("oops") || err.to_string().contains("unknown"));
    }

    #[test]
    fn missing_workflow_table_defaults_empty() {
        let cfg = parse("").expect("config without [workflow] should load");
        assert!(cfg.workflow.automations.is_empty());
    }
}
