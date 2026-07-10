//! Health checks that run on every CLI invocation and surface warnings through
//! the MCP server. Health checks are **never** auto-fixed — they only report.
//! Use `ticketry fix` to apply fixes interactively.

use serde::Serialize;
use std::path::Path;

use crate::Database;

mod checks;
mod fixes;
mod helpers;

use checks::{
    check_bare_ticket_refs, check_body_rules, check_db_not_tracked, check_depends_on_slugs,
    check_field_schema, check_gitignore, check_hierarchy_rules, check_milestone_migration,
    check_reserved_extra_fields, check_stale_fetch, check_stale_ticket_links,
    check_status_conflicts, check_workflow_rules,
};

pub use fixes::run_fixes;

/// Severity of a health issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// A single health issue detected by a check.
#[derive(Debug, Clone, Serialize)]
pub struct HealthIssue {
    pub severity: Severity,
    /// Machine-readable code (e.g. "DB_TRACKED_IN_GIT").
    pub code: &'static str,
    /// Short human-readable title.
    pub title: String,
    /// Longer explanation and suggested fix.
    pub detail: String,
    /// Whether `ticketry fix` can resolve this automatically.
    pub fixable: bool,
}

impl HealthIssue {
    fn error(
        code: &'static str,
        title: impl Into<String>,
        detail: impl Into<String>,
        fixable: bool,
    ) -> Self {
        Self {
            severity: Severity::Error,
            code,
            title: title.into(),
            detail: detail.into(),
            fixable,
        }
    }
    fn warn(
        code: &'static str,
        title: impl Into<String>,
        detail: impl Into<String>,
        fixable: bool,
    ) -> Self {
        Self {
            severity: Severity::Warning,
            code,
            title: title.into(),
            detail: detail.into(),
            fixable,
        }
    }
    #[allow(dead_code)]
    fn info(
        code: &'static str,
        title: impl Into<String>,
        detail: impl Into<String>,
        fixable: bool,
    ) -> Self {
        Self {
            severity: Severity::Info,
            code,
            title: title.into(),
            detail: detail.into(),
            fixable,
        }
    }
}

/// Run all health checks and return any issues found.
pub fn run_checks(db: &Database, repo_root: &Path, branch: &str) -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    check_db_not_tracked(&mut issues, repo_root);
    check_gitignore(&mut issues, repo_root);
    check_stale_fetch(&mut issues, repo_root);
    check_status_conflicts(&mut issues, db, repo_root, branch);
    check_depends_on_slugs(&mut issues, db, branch);
    check_reserved_extra_fields(&mut issues, db, branch);
    check_bare_ticket_refs(&mut issues, db, repo_root, branch);
    check_stale_ticket_links(&mut issues, db, repo_root, branch);
    check_workflow_rules(&mut issues, db, repo_root, branch);
    check_field_schema(&mut issues, db, repo_root, branch);
    check_hierarchy_rules(&mut issues, db, repo_root, branch);
    check_body_rules(&mut issues, db, repo_root, branch);
    check_milestone_migration(&mut issues, repo_root);
    issues
}

#[cfg(test)]
mod tests {
    use super::checks::{
        check_body_rules, check_field_schema, check_milestone_migration, check_workflow_rules,
    };
    use super::helpers::ticket_fields_from_db;
    use super::*;
    use crate::ticket::Ticket;
    use chrono::Utc;
    use std::collections::BTreeMap;
    use tempfile::TempDir;

    /// Minimal `.ticketry.toml` with one workflow rule that fires when a ticket
    /// transitions to "done" but lacks a required `reviewed` field.
    fn write_config_with_rule(dir: &TempDir) {
        let toml = r#"
[statuses]
list = ["todo", "in-progress", "done"]
default = "todo"

[[workflow.rules]]
code = "review-required"
on_transition_to = "done"
message = "Ticket must be reviewed before marking done."
require = { field = "reviewed", present = true }
"#;
        std::fs::write(dir.path().join(".ticketry.toml"), toml).unwrap();
    }

    /// Build a minimal Ticket suitable for `upsert_ticket` — only the fields
    /// that matter for this test need meaningful values.
    fn make_ticket(
        id: &str,
        slug: &str,
        status: &str,
        extra: BTreeMap<String, serde_yaml::Value>,
    ) -> Ticket {
        Ticket {
            id: id.to_string(),
            slug: slug.to_string(),
            status: status.to_string(),
            branch: "main".to_string(),
            title: "Test ticket".to_string(),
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
            ticket_type: None,
            is_milestone: false,
            parent_id: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            path: std::path::PathBuf::from("/tmp/test.task.md"),
            description: String::new(),
            extra,
        }
    }

    #[test]
    fn check_workflow_rules_surfaces_violation_for_missing_required_field() {
        let dir = TempDir::new().unwrap();
        write_config_with_rule(&dir);

        // Create a DB in the temp dir.
        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        // Ticket is "done" but missing the `reviewed` field → should violate.
        let ticket = make_ticket(
            "aaaaaaaa-0000-0000-0000-000000000001",
            "task-1",
            "done",
            BTreeMap::new(), // no `reviewed` field
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_workflow_rules(&mut issues, &db, dir.path(), "main");

        assert_eq!(issues.len(), 1, "expected exactly one violation");
        let issue = &issues[0];
        assert_eq!(issue.code, "WORKFLOW_RULE_VIOLATION");
        assert!(!issue.fixable, "workflow violations are never auto-fixable");
        assert!(issue.detail.contains("task-1"), "detail must name the slug");
        assert!(
            issue.detail.contains("review-required"),
            "detail must name the rule code"
        );
        assert!(issue.detail.contains("done"), "detail must name the status");
    }

    #[test]
    fn check_workflow_rules_no_issue_when_requirement_satisfied() {
        let dir = TempDir::new().unwrap();
        write_config_with_rule(&dir);

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        // Ticket is "done" AND has `reviewed: true` → no violation.
        let mut extra = BTreeMap::new();
        extra.insert("reviewed".to_string(), serde_yaml::Value::Bool(true));
        let ticket = make_ticket(
            "aaaaaaaa-0000-0000-0000-000000000002",
            "task-2",
            "done",
            extra,
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_workflow_rules(&mut issues, &db, dir.path(), "main");

        assert!(issues.is_empty(), "satisfied rule must produce no issue");
    }

    #[test]
    fn check_workflow_rules_ignores_tickets_in_other_statuses() {
        let dir = TempDir::new().unwrap();
        write_config_with_rule(&dir);

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        // Ticket is "todo" (not "done") — the rule does not fire.
        let ticket = make_ticket(
            "aaaaaaaa-0000-0000-0000-000000000003",
            "task-3",
            "todo",
            BTreeMap::new(),
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_workflow_rules(&mut issues, &db, dir.path(), "main");

        assert!(
            issues.is_empty(),
            "rule for 'done' must not fire on a 'todo' ticket"
        );
    }

    #[test]
    fn check_workflow_rules_one_issue_per_violation_no_duplicates() {
        let dir = TempDir::new().unwrap();
        // Two rules, both firing on the same ticket.
        let toml = r#"
[statuses]
list = ["todo", "done"]
default = "todo"

[[workflow.rules]]
code = "rule-a"
on_transition_to = "done"
message = "Field a required."
require = { field = "a", present = true }

[[workflow.rules]]
code = "rule-b"
on_transition_to = "done"
message = "Field b required."
require = { field = "b", present = true }
"#;
        std::fs::write(dir.path().join(".ticketry.toml"), toml).unwrap();

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        let ticket = make_ticket(
            "aaaaaaaa-0000-0000-0000-000000000004",
            "task-4",
            "done",
            BTreeMap::new(), // both a and b missing
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_workflow_rules(&mut issues, &db, dir.path(), "main");

        // Expect two issues — one per rule violation.
        assert_eq!(
            issues.len(),
            2,
            "each rule violation must produce its own health issue"
        );
        let codes: Vec<&str> = issues.iter().map(|i| i.detail.as_str()).collect();
        assert!(codes.iter().any(|d| d.contains("rule-a")));
        assert!(codes.iter().any(|d| d.contains("rule-b")));
    }

    // ── check_field_schema tests (task-92) ────────────────────────────────────

    /// Write a `.ticketry.toml` with one `[[ticket_types]]` entry that has a
    /// required `severity` enum field.
    fn write_config_with_field_schema(dir: &TempDir) {
        let toml = r#"
[statuses]
list = ["todo", "done"]
default = "todo"

[[ticket_types]]
name = "bug"
prefix = "bug"

  [[ticket_types.fields]]
  name = "severity"
  type = "enum"
  required = true
  allowed_values = ["low", "medium", "high"]
"#;
        std::fs::write(dir.path().join(".ticketry.toml"), toml).unwrap();
    }

    fn make_typed_ticket(
        id: &str,
        slug: &str,
        ticket_type: Option<&str>,
        extra: BTreeMap<String, serde_yaml::Value>,
    ) -> Ticket {
        Ticket {
            id: id.to_string(),
            slug: slug.to_string(),
            status: "todo".to_string(),
            branch: "main".to_string(),
            title: "Test ticket".to_string(),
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
            ticket_type: ticket_type.map(|s| s.to_string()),
            is_milestone: false,
            parent_id: None,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            path: std::path::PathBuf::from("/tmp/test.task.md"),
            description: String::new(),
            extra,
        }
    }

    #[test]
    fn check_field_schema_surfaces_missing_required_field() {
        let dir = TempDir::new().unwrap();
        write_config_with_field_schema(&dir);

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        // Bug ticket missing the required `severity` field.
        let ticket = make_typed_ticket(
            "aaaaaaaa-0000-0000-0000-000000000010",
            "bug-1",
            Some("bug"),
            BTreeMap::new(),
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_field_schema(&mut issues, &db, dir.path(), "main");

        assert_eq!(issues.len(), 1, "expected one field schema violation");
        let issue = &issues[0];
        assert_eq!(issue.code, "FIELD_SCHEMA_VIOLATION");
        assert!(!issue.fixable);
        assert!(issue.detail.contains("bug-1"), "detail must name the slug");
        assert!(
            issue.detail.contains("severity"),
            "detail must name the field"
        );
    }

    #[test]
    fn check_field_schema_no_issue_when_required_field_present() {
        let dir = TempDir::new().unwrap();
        write_config_with_field_schema(&dir);

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        let mut extra = BTreeMap::new();
        extra.insert(
            "severity".to_string(),
            serde_yaml::Value::String("high".to_string()),
        );
        let ticket = make_typed_ticket(
            "aaaaaaaa-0000-0000-0000-000000000011",
            "bug-2",
            Some("bug"),
            extra,
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_field_schema(&mut issues, &db, dir.path(), "main");

        assert!(issues.is_empty(), "valid field value must produce no issue");
    }

    #[test]
    fn check_field_schema_skips_unconfigured_type() {
        let dir = TempDir::new().unwrap();
        write_config_with_field_schema(&dir);

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        // Type "task" is not in the config — skip validation entirely.
        let ticket = make_typed_ticket(
            "aaaaaaaa-0000-0000-0000-000000000012",
            "task-1",
            Some("task"),
            BTreeMap::new(),
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_field_schema(&mut issues, &db, dir.path(), "main");

        assert!(issues.is_empty(), "unconfigured type must be skipped");
    }

    #[test]
    fn check_field_schema_skips_ticket_with_no_type() {
        let dir = TempDir::new().unwrap();
        write_config_with_field_schema(&dir);

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        // No ticket_type set — must not produce violations.
        let ticket = make_typed_ticket(
            "aaaaaaaa-0000-0000-0000-000000000013",
            "task-2",
            None,
            BTreeMap::new(),
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_field_schema(&mut issues, &db, dir.path(), "main");

        assert!(issues.is_empty(), "ticket with no type must be skipped");
    }

    #[test]
    fn ticket_fields_from_db_includes_core_and_extra_fields() {
        let mut extra = BTreeMap::new();
        extra.insert("reviewed".to_string(), serde_yaml::Value::Bool(true));
        extra.insert(
            "pr_url".to_string(),
            serde_yaml::Value::String("https://example.com/1".to_string()),
        );

        let ticket = make_ticket(
            "aaaaaaaa-0000-0000-0000-000000000005",
            "task-5",
            "done",
            extra,
        );
        let fields = ticket_fields_from_db(&ticket);

        assert_eq!(
            fields.get("status"),
            Some(&serde_json::Value::String("done".to_string()))
        );
        assert_eq!(fields.get("reviewed"), Some(&serde_json::Value::Bool(true)));
        assert_eq!(
            fields.get("pr_url"),
            Some(&serde_json::Value::String(
                "https://example.com/1".to_string()
            ))
        );
    }

    // ── check_body_rules tests (task-99) ───────────────────────────────────────

    fn write_config_with_body_rules(dir: &TempDir, severity: &str) {
        let toml = format!(
            r#"
[statuses]
list = ["todo", "done"]
default = "todo"

[[ticket_types]]
name = "task"
prefix = "task"

  [[ticket_types.body_rules]]
  type = "required_heading"
  heading = "Goals"
  level = 2
  severity = "{severity}"
"#
        );
        std::fs::write(dir.path().join(".ticketry.toml"), toml).unwrap();
    }

    fn make_body_rule_ticket(id: &str, slug: &str, body: &str) -> Ticket {
        let mut ticket = make_typed_ticket(id, slug, Some("task"), BTreeMap::new());
        ticket.description = body.to_string();
        ticket
    }

    #[test]
    fn check_body_rules_surfaces_error_violation() {
        let dir = TempDir::new().unwrap();
        write_config_with_body_rules(&dir, "error");

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();
        db.upsert_ticket(&make_body_rule_ticket(
            "aaaaaaaa-0000-0000-0000-000000000020",
            "task-20",
            "## Background\n\nNo goals section.",
        ))
        .unwrap();

        let mut issues = Vec::new();
        check_body_rules(&mut issues, &db, dir.path(), "main");

        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "BODY_RULE_VIOLATION");
        assert_eq!(issues[0].severity, Severity::Error);
        assert!(!issues[0].fixable);
        assert!(issues[0].detail.contains("task-20"));
        assert!(issues[0].detail.contains("Goals"));
    }

    #[test]
    fn check_body_rules_maps_warning_severity_alias() {
        let dir = TempDir::new().unwrap();
        write_config_with_body_rules(&dir, "warning");

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();
        db.upsert_ticket(&make_body_rule_ticket(
            "aaaaaaaa-0000-0000-0000-000000000021",
            "task-21",
            "## Background\n\nNo goals section.",
        ))
        .unwrap();

        let mut issues = Vec::new();
        check_body_rules(&mut issues, &db, dir.path(), "main");

        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].severity, Severity::Warning);
    }

    #[test]
    fn check_body_rules_ignores_headings_inside_fenced_code() {
        let dir = TempDir::new().unwrap();
        write_config_with_body_rules(&dir, "error");

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();
        db.upsert_ticket(&make_body_rule_ticket(
            "aaaaaaaa-0000-0000-0000-000000000022",
            "task-22",
            "```\n## Goals\n```\n\nNo real goals section.",
        ))
        .unwrap();

        let mut issues = Vec::new();
        check_body_rules(&mut issues, &db, dir.path(), "main");

        assert_eq!(
            issues.len(),
            1,
            "heading inside fenced code must not satisfy the rule"
        );
    }

    #[test]
    fn check_milestone_migration_surfaces_legacy_files() {
        let dir = TempDir::new().unwrap();
        let work = dir.path().join("work");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(
            work.join("milestone-1.milestone.md"),
            "---\n\
id: ms-1\n\
slug: milestone-1\n\
status: todo\n\
is_milestone: true\n\
title: M\n\
created_at: '2024-01-01T00:00:00Z'\n\
updated_at: '2024-01-01T00:00:00Z'\n\
---\n",
        )
        .unwrap();

        let mut issues = Vec::new();
        check_milestone_migration(&mut issues, dir.path());
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "MILESTONE_MIGRATION");
        assert!(issues[0].fixable);
    }

    #[test]
    fn check_body_rules_no_issue_when_heading_present() {
        let dir = TempDir::new().unwrap();
        write_config_with_body_rules(&dir, "error");

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();
        db.upsert_ticket(&make_body_rule_ticket(
            "aaaaaaaa-0000-0000-0000-000000000023",
            "task-23",
            "## goals\n\nCase-insensitive match.",
        ))
        .unwrap();

        let mut issues = Vec::new();
        check_body_rules(&mut issues, &db, dir.path(), "main");

        assert!(issues.is_empty());
    }
}
