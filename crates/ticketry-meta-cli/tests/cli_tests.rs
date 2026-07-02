use std::process::Command;

use ticketry_meta::{parse_meta, Priority};
use ticketry_meta_cli::column_output;

const SAMPLE_TASK: &str = "\
---
id: 550e8400-e29b-41d4-a716-446655440000
slug: task-42
status: in-progress
title: Example ticket
assignee: alice
labels:
- backend
- urgent
priority: high
created_at: '2024-01-01T00:00:00Z'
updated_at: '2024-06-01T12:00:00Z'
---
";

#[test]
fn column_output_maps_meta_fields() {
    let meta = parse_meta(SAMPLE_TASK).unwrap();
    let columns = column_output(&meta);
    assert_eq!(columns.status, "in-progress");
    assert_eq!(columns.assignee, "alice");
    assert_eq!(columns.priority, "high");
    assert_eq!(columns.labels, "backend, urgent");
}

#[test]
fn column_output_handles_missing_optional_fields() {
    let content = "\
---
id: task-1
status: todo
title: Bare ticket
created_at: '2024-01-01T00:00:00Z'
updated_at: '2024-01-01T00:00:00Z'
---
";
    let meta = parse_meta(content).unwrap();
    let columns = column_output(&meta);
    assert_eq!(columns.status, "todo");
    assert!(columns.assignee.is_empty());
    assert!(columns.priority.is_empty());
    assert!(columns.labels.is_empty());
}

#[test]
fn column_output_priority_variants() {
    for (yaml, expected) in [
        ("critical", "critical"),
        ("high", "high"),
        ("medium", "medium"),
        ("low", "low"),
    ] {
        let content = format!(
            "\
---
id: task-1
status: todo
title: Test
priority: {yaml}
created_at: '2024-01-01T00:00:00Z'
updated_at: '2024-01-01T00:00:00Z'
---
"
        );
        let meta = parse_meta(&content).unwrap();
        let columns = column_output(&meta);
        assert_eq!(columns.priority, expected, "priority yaml = {yaml}");
        assert_eq!(
            meta.priority,
            Some(match yaml {
                "critical" => Priority::Critical,
                "high" => Priority::High,
                "medium" => Priority::Medium,
                "low" => Priority::Low,
                _ => unreachable!(),
            })
        );
    }
}

#[test]
fn cli_prints_json_for_ticket_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("task-99.task.md");
    std::fs::write(&path, SAMPLE_TASK).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_ticketry-meta-cli"))
        .arg(&path)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["status"], "in-progress");
    assert_eq!(json["assignee"], "alice");
    assert_eq!(json["priority"], "high");
    assert_eq!(json["labels"], "backend, urgent");
}

#[test]
fn cli_errors_for_non_ticket_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.md");
    std::fs::write(&path, SAMPLE_TASK).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_ticketry-meta-cli"))
        .arg(&path)
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Not a ticket file"));
}
