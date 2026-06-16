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
