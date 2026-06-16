use std::path::Path;

use ticketry_meta::{is_ticket_path, parse_meta, read_meta, Priority, TicketMeta};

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
ticket_type: task
created_at: '2024-01-01T00:00:00Z'
updated_at: '2024-06-01T12:00:00Z'
---

Body text here.
";

const SAMPLE_MILESTONE: &str = "\
---
id: 660e8400-e29b-41d4-a716-446655440001
slug: milestone-3
status: todo
is_milestone: true
title: Q2 goals
created_at: '2024-01-01T00:00:00Z'
updated_at: '2024-01-01T00:00:00Z'
---
";

#[test]
fn is_ticket_path_recognizes_extensions() {
    assert!(is_ticket_path(Path::new("work/task-1.task.md")));
    assert!(is_ticket_path(Path::new("work/milestone-1.milestone.md")));
    assert!(is_ticket_path(Path::new("work/doc-1.doc.md")));
    assert!(is_ticket_path(Path::new("work/decision-1.decision.md")));
    assert!(!is_ticket_path(Path::new("README.md")));
    assert!(!is_ticket_path(Path::new("work/task-1.md")));
}

#[test]
fn parse_meta_extracts_frontmatter_fields() {
    let meta = parse_meta(SAMPLE_TASK).unwrap();
    assert_eq!(meta.id, "550e8400-e29b-41d4-a716-446655440000");
    assert_eq!(meta.slug, "task-42");
    assert_eq!(meta.resolved_slug(), "task-42");
    assert_eq!(meta.status, "in-progress");
    assert_eq!(meta.title, "Example ticket");
    assert_eq!(meta.assignee.as_deref(), Some("alice"));
    assert_eq!(meta.labels, vec!["backend", "urgent"]);
    assert_eq!(meta.priority, Some(Priority::High));
    assert_eq!(meta.ticket_type.as_deref(), Some("task"));
    assert!(!meta.is_milestone);
}

#[test]
fn parse_meta_defaults_slug_to_id() {
    let content = "\
---
id: task-51
status: done
title: Legacy ticket
created_at: '2024-01-01T00:00:00Z'
updated_at: '2024-01-01T00:00:00Z'
---
";
    let meta = parse_meta(content).unwrap();
    assert_eq!(meta.slug, "task-51");
    assert_eq!(meta.resolved_slug(), "task-51");
}

#[test]
fn parse_meta_milestone_flag() {
    let meta = parse_meta(SAMPLE_MILESTONE).unwrap();
    assert!(meta.is_milestone);
    assert_eq!(meta.slug, "milestone-3");
}

#[test]
fn parse_meta_relations_and_milestones() {
    let content = "\
---
id: abc-123
slug: task-1
status: todo
title: Test
milestones:
- ms-uuid-1
relations:
  contains:
  - src-uuid-1
  blocks:
  - src-uuid-2
created_at: '2024-01-01T00:00:00Z'
updated_at: '2024-01-01T00:00:00Z'
---
";
    let meta = parse_meta(content).unwrap();
    assert_eq!(meta.milestones, vec!["ms-uuid-1"]);
    assert_eq!(
        meta.relations.get("contains"),
        Some(&vec!["src-uuid-1".to_string()])
    );
    assert_eq!(
        meta.relations.get("blocks"),
        Some(&vec!["src-uuid-2".to_string()])
    );
}

#[test]
fn parse_meta_preserves_extra_fields() {
    let content = "\
---
id: abc-123
slug: task-1
status: todo
title: Test
preferred-model: opus
created_at: '2024-01-01T00:00:00Z'
updated_at: '2024-01-01T00:00:00Z'
---
";
    let meta = parse_meta(content).unwrap();
    assert_eq!(
        meta.extra.get("preferred-model").and_then(|v| v.as_str()),
        Some("opus")
    );
}

#[test]
fn read_meta_from_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("task-99.task.md");
    std::fs::write(&path, SAMPLE_TASK).unwrap();

    let meta = read_meta(&path).unwrap();
    assert_eq!(meta.slug, "task-42");
    assert_eq!(meta.assignee.as_deref(), Some("alice"));
}

#[test]
fn read_meta_rejects_non_ticket_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.md");
    std::fs::write(&path, SAMPLE_TASK).unwrap();

    let err = read_meta(&path).unwrap_err();
    assert!(err.to_string().contains("Not a ticket file"));
}

#[test]
fn parse_meta_missing_frontmatter_errors() {
    let err = parse_meta("# Just markdown").unwrap_err();
    assert!(err.to_string().contains("Missing YAML frontmatter"));
}

#[test]
fn ticket_meta_serializes_to_json() {
    let meta = parse_meta(SAMPLE_TASK).unwrap();
    let json = serde_json::to_string(&meta).unwrap();
    let reparsed: TicketMeta = serde_json::from_str(&json).unwrap();
    assert_eq!(reparsed.slug, meta.slug);
    assert_eq!(reparsed.status, meta.status);
    assert_eq!(reparsed.assignee, meta.assignee);
}
