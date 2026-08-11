use serde_json::json;

use crate::dispatch::dispatch_tool;
use crate::test_helpers::{mk_ticket, TestServer};

#[test]
fn unknown_tool_returns_error() {
    let ts = TestServer::new();
    let err = dispatch_tool(&ts.server, "nonexistent", &json!({}), &ts.branch)
        .unwrap_err()
        .to_string();
    assert!(err.contains("Unknown tool"));
}

#[test]
fn list_tickets_invalid_mode_fails_fast() {
    let ts = TestServer::new();
    let err = dispatch_tool(
        &ts.server,
        "list_tickets",
        &json!({ "mode": "bogus" }),
        &ts.branch,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("Invalid mode"));
}

#[test]
fn list_tickets_all_mode_returns_tickets() {
    let mut ts = TestServer::new();
    let path = ts.server.repo_root.join("work/task-1.task.md");
    ts.insert_ticket(mk_ticket("uuid-1", "task-1", &ts.branch, "todo", path));

    let result = dispatch_tool(
        &ts.server,
        "list_tickets",
        &json!({ "mode": "all" }),
        &ts.branch,
    )
    .expect("list all");

    let tickets = result["tickets"].as_array().expect("tickets array");
    assert_eq!(tickets.len(), 1);
    assert_eq!(tickets[0]["slug"], "task-1");
    assert_eq!(tickets[0]["path"], "work/task-1.task.md");
    assert_eq!(
        tickets[0]["full_path"],
        ts.server
            .repo_root
            .join("work/task-1.task.md")
            .to_string_lossy()
            .into_owned()
    );
}

#[test]
fn list_tickets_invalid_mode_uppercase_fails_fast() {
    let ts = TestServer::new();
    let err = dispatch_tool(
        &ts.server,
        "list_tickets",
        &json!({ "mode": "ALL" }),
        &ts.branch,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("Invalid mode"));
}

#[test]
fn list_tickets_blocked_mode_returns_blocked_only() {
    let mut ts = TestServer::new();
    let root = ts.server.repo_root.clone();
    ts.insert_ticket(mk_ticket(
        "uuid-blocker",
        "task-blocker",
        &ts.branch,
        "todo",
        root.join("work/task-blocker.task.md"),
    ));
    let mut blocked = mk_ticket(
        "uuid-blocked",
        "task-blocked",
        &ts.branch,
        "todo",
        root.join("work/task-blocked.task.md"),
    );
    blocked.depends_on = vec!["uuid-blocker".to_string()];
    ts.insert_ticket(blocked);

    let result = dispatch_tool(
        &ts.server,
        "list_tickets",
        &json!({ "mode": "blocked" }),
        &ts.branch,
    )
    .expect("list blocked");

    let tickets = result["tickets"].as_array().expect("tickets array");
    assert_eq!(tickets.len(), 1);
    assert_eq!(tickets[0]["slug"], "task-blocked");
}

#[test]
fn list_tickets_all_includes_tickets_on_other_branches() {
    let mut ts = TestServer::new();
    let root = ts.server.repo_root.clone();
    ts.insert_ticket(mk_ticket(
        "uuid-main",
        "task-main",
        &ts.branch,
        "todo",
        root.join("work/task-main.task.md"),
    ));
    ts.insert_ticket(mk_ticket(
        "uuid-feature",
        "task-feature",
        "feature",
        "in-progress",
        root.join("work/task-feature.task.md"),
    ));

    let result = dispatch_tool(
        &ts.server,
        "list_tickets",
        &json!({ "mode": "all" }),
        &ts.branch,
    )
    .expect("list all");

    let tickets = result["tickets"].as_array().expect("tickets array");
    assert!(
        tickets.iter().any(|t| t["slug"] == "task-main"),
        "expected main-branch ticket in tickets list"
    );

    let ghosts = result["tickets_on_other_branches"]
        .as_array()
        .expect("ghost tickets array");
    assert_eq!(ghosts.len(), 1);
    assert_eq!(ghosts[0]["slug"], "task-feature");
    assert_eq!(ghosts[0]["source_branch"], "feature");
    assert!(ghosts[0].get("id").is_some());
    assert!(ghosts[0].get("status").is_some());
}

#[test]
fn list_tickets_next_mode_returns_unblocked() {
    let mut ts = TestServer::new();
    let root = ts.server.repo_root.clone();
    ts.insert_ticket(mk_ticket(
        "uuid-ready",
        "task-ready",
        &ts.branch,
        "todo",
        root.join("work/task-ready.task.md"),
    ));
    ts.insert_ticket(mk_ticket(
        "uuid-done",
        "task-done",
        &ts.branch,
        "done",
        root.join("work/task-done.task.md"),
    ));

    let result = dispatch_tool(
        &ts.server,
        "list_tickets",
        &json!({ "mode": "next" }),
        &ts.branch,
    )
    .expect("list next");

    let tickets = result["tickets"].as_array().expect("tickets array");
    assert_eq!(tickets.len(), 1);
    assert_eq!(tickets[0]["slug"], "task-ready");
}

#[test]
fn get_ticket_by_uuid_returns_full_ticket() {
    let mut ts = TestServer::new();
    ts.insert_ticket(mk_ticket(
        "uuid-abc",
        "task-abc",
        &ts.branch,
        "in-progress",
        ts.server.repo_root.join("work/task-abc.task.md"),
    ));

    let result = dispatch_tool(
        &ts.server,
        "get_ticket",
        &json!({ "id": "uuid-abc" }),
        &ts.branch,
    )
    .expect("get by uuid");

    assert_eq!(result["id"], "uuid-abc");
    assert_eq!(result["status"], "in-progress");
    assert_eq!(result["path"], "work/task-abc.task.md");
    assert_eq!(
        result["full_path"],
        ts.server
            .repo_root
            .join("work/task-abc.task.md")
            .to_string_lossy()
            .into_owned()
    );
}

#[test]
fn get_ticket_missing_id_fails_validation() {
    let ts = TestServer::new();
    let err = dispatch_tool(&ts.server, "get_ticket", &json!({ "id": "" }), &ts.branch)
        .unwrap_err()
        .to_string();
    assert!(err.contains("Missing required argument: id"));
}

#[test]
fn get_ticket_omitted_id_fails_validation() {
    let ts = TestServer::new();
    let err = dispatch_tool(&ts.server, "get_ticket", &json!({}), &ts.branch)
        .unwrap_err()
        .to_string();
    assert!(err.contains("Invalid tool arguments"));
}

#[test]
fn get_ticket_ambiguous_slug_returns_matches() {
    let mut ts = TestServer::new();
    let root = ts.server.repo_root.clone();
    ts.insert_ticket(mk_ticket(
        "uuid-a",
        "dup-slug",
        &ts.branch,
        "todo",
        root.join("work/a.task.md"),
    ));
    ts.insert_ticket(mk_ticket(
        "uuid-b",
        "dup-slug",
        &ts.branch,
        "done",
        root.join("work/b.task.md"),
    ));

    let result = dispatch_tool(
        &ts.server,
        "get_ticket",
        &json!({ "id": "dup-slug" }),
        &ts.branch,
    )
    .expect("ambiguous slug");

    assert_eq!(result["ambiguous"], true);
    assert_eq!(result["matches"].as_array().unwrap().len(), 2);
}

#[test]
fn get_ticket_cross_branch_returns_branch_states() {
    let mut ts = TestServer::new();
    let root = ts.server.repo_root.clone();
    ts.insert_ticket(mk_ticket(
        "uuid-other",
        "task-other",
        "feature",
        "todo",
        root.join("work/task-other.task.md"),
    ));

    let result = dispatch_tool(
        &ts.server,
        "get_ticket",
        &json!({ "id": "uuid-other" }),
        &ts.branch,
    )
    .expect("cross branch");

    assert_eq!(result["present_on_current_branch"], false);
    assert!(!result["branch_states"].as_array().unwrap().is_empty());
}

#[test]
fn get_ticket_not_found_returns_error() {
    let ts = TestServer::new();
    let err = dispatch_tool(
        &ts.server,
        "get_ticket",
        &json!({ "id": "missing-id" }),
        &ts.branch,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("not found"));
}

#[test]
fn set_status_invalid_status_fails() {
    let mut ts = TestServer::new();
    let path = ts.server.repo_root.join("work/task-1.task.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let content = "---\nid: uuid-1\nslug: task-1\nstatus: todo\ntitle: T\ncreated_at: '2026-01-01T00:00:00Z'\nupdated_at: '2026-01-01T00:00:00Z'\n---\n\n";
    std::fs::write(&path, content).unwrap();
    ts.insert_ticket(mk_ticket("uuid-1", "task-1", &ts.branch, "todo", path));

    let err = dispatch_tool(
        &ts.server,
        "set_status",
        &json!({ "id": "uuid-1", "status": "not-a-status" }),
        &ts.branch,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("Invalid status"));
}

#[test]
fn set_status_missing_status_fails_validation() {
    let ts = TestServer::new();
    let err = dispatch_tool(
        &ts.server,
        "set_status",
        &json!({ "id": "uuid-1", "status": "" }),
        &ts.branch,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("Missing required argument: status"));
}

#[test]
fn set_status_missing_id_fails_validation() {
    let ts = TestServer::new();
    let err = dispatch_tool(
        &ts.server,
        "set_status",
        &json!({ "status": "done" }),
        &ts.branch,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("Invalid tool arguments"));
}

#[test]
fn create_ticket_malformed_milestones_fails_validation() {
    let ts = TestServer::new();
    let err = dispatch_tool(
        &ts.server,
        "create_ticket",
        &json!({ "title": "New", "milestones": "not-an-array" }),
        &ts.branch,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("Invalid tool arguments"));
}

#[test]
fn board_malformed_include_archived_fails_validation() {
    let ts = TestServer::new();
    let err = dispatch_tool(
        &ts.server,
        "board",
        &json!({ "include_archived": "yes" }),
        &ts.branch,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("Invalid tool arguments"));
}

#[test]
fn board_returns_columns_by_status() {
    let mut ts = TestServer::new();
    let root = ts.server.repo_root.clone();
    ts.insert_ticket(mk_ticket(
        "uuid-todo",
        "task-todo",
        &ts.branch,
        "todo",
        root.join("work/task-todo.task.md"),
    ));
    ts.insert_ticket(mk_ticket(
        "uuid-done",
        "task-done",
        &ts.branch,
        "done",
        root.join("work/task-done.task.md"),
    ));

    let result = dispatch_tool(&ts.server, "board", &json!({}), &ts.branch).expect("board");

    let columns = result["columns"].as_object().expect("columns object");
    assert_eq!(columns["todo"].as_array().unwrap().len(), 1);
    assert_eq!(columns["done"].as_array().unwrap().len(), 1);

    let todo = &columns["todo"].as_array().unwrap()[0];
    assert_eq!(todo["path"], "work/task-todo.task.md");
    assert_eq!(
        todo["full_path"],
        root.join("work/task-todo.task.md")
            .to_string_lossy()
            .into_owned()
    );
}

#[test]
fn delete_ticket_removes_ticket() {
    let mut ts = TestServer::new();
    let path = ts.server.repo_root.join("work/task-del.task.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let content = "---\nid: uuid-del\nslug: task-del\nstatus: todo\ntitle: T\ncreated_at: '2026-01-01T00:00:00Z'\nupdated_at: '2026-01-01T00:00:00Z'\n---\n\n";
    std::fs::write(&path, content).unwrap();
    ts.insert_ticket(mk_ticket(
        "uuid-del",
        "task-del",
        &ts.branch,
        "todo",
        path.clone(),
    ));

    let result = dispatch_tool(
        &ts.server,
        "delete_ticket",
        &json!({ "id": "uuid-del" }),
        &ts.branch,
    )
    .expect("delete ticket");

    assert_eq!(result["deleted"], "uuid-del");
    assert!(!path.exists());
    assert!(ts.server.db.get_ticket("uuid-del", &ts.branch).is_err());
}

#[test]
fn set_status_returns_empty_automations_when_none_configured() {
    let mut ts = TestServer::new();
    let path = ts.server.repo_root.join("work/task-1.task.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let content = "---\nid: uuid-1\nslug: task-1\nstatus: todo\ntitle: T\ncreated_at: '2026-01-01T00:00:00Z'\nupdated_at: '2026-01-01T00:00:00Z'\n---\n\n";
    std::fs::write(&path, content).unwrap();
    ts.insert_ticket(mk_ticket("uuid-1", "task-1", &ts.branch, "todo", path));

    let result = dispatch_tool(
        &ts.server,
        "set_status",
        &json!({ "id": "uuid-1", "status": "done" }),
        &ts.branch,
    )
    .expect("set status");

    assert_eq!(result["status"], "done");
    assert!(result["automations_applied"].as_array().unwrap().is_empty());
}

#[test]
fn set_status_includes_automations_applied() {
    use ticketry_core::config::{Action, Automation, Target, Trigger, WorkflowConfig};

    let mut ts = TestServer::new();
    ts.server.config.workflow = WorkflowConfig {
        rules: vec![],
        automations: vec![Automation {
            code: "mark-done".to_string(),
            enabled: true,
            when: Trigger::StatusBecomes {
                status_becomes: "done".to_string(),
            },
            condition: None,
            then: Action::SetStatus {
                on: Target::Current,
                relation: None,
                set_status: "archived".to_string(),
            },
        }],
    };

    let path = ts.server.repo_root.join("work/task-auto.task.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let content = "---\nid: uuid-auto\nslug: task-auto\nstatus: todo\ntitle: T\ncreated_at: '2026-01-01T00:00:00Z'\nupdated_at: '2026-01-01T00:00:00Z'\n---\n\n";
    std::fs::write(&path, content).unwrap();
    ts.insert_ticket(mk_ticket(
        "uuid-auto",
        "task-auto",
        &ts.branch,
        "todo",
        path,
    ));

    let result = dispatch_tool(
        &ts.server,
        "set_status",
        &json!({ "id": "uuid-auto", "status": "done" }),
        &ts.branch,
    )
    .expect("set status");

    let applied = result["automations_applied"]
        .as_array()
        .expect("applied array");
    assert_eq!(applied.len(), 1);
    assert_eq!(applied[0]["target"], "task-auto");
    assert_eq!(applied[0]["action"], "archived");
    assert_eq!(applied[0]["code"], "mark-done");
}

#[test]
fn move_ticket_alias_sets_status() {
    let mut ts = TestServer::new();
    let path = ts.server.repo_root.join("work/task-move.task.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let content = "---\nid: uuid-move\nslug: task-move\nstatus: todo\ntitle: T\ncreated_at: '2026-01-01T00:00:00Z'\nupdated_at: '2026-01-01T00:00:00Z'\n---\n\n";
    std::fs::write(&path, content).unwrap();
    ts.insert_ticket(mk_ticket(
        "uuid-move",
        "task-move",
        &ts.branch,
        "todo",
        path,
    ));

    let result = dispatch_tool(
        &ts.server,
        "move_ticket",
        &json!({ "id": "uuid-move", "status": "done" }),
        &ts.branch,
    )
    .expect("move ticket");

    assert_eq!(result["id"], "uuid-move");
    assert_eq!(result["status"], "done");

    let updated = ts
        .server
        .db
        .get_ticket("uuid-move", &ts.branch)
        .expect("ticket still exists");
    assert_eq!(updated.status, "done");
}

#[test]
fn create_ticket_invalid_type_fails() {
    let ts = TestServer::new();
    let err = dispatch_tool(
        &ts.server,
        "create_ticket",
        &json!({ "title": "New", "ticket_type": "bogus" }),
        &ts.branch,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("Invalid ticket type"));
}

#[test]
fn find_ticket_commits_requires_ids() {
    let ts = TestServer::new();
    let err = dispatch_tool(&ts.server, "find_ticket_commits", &json!({}), &ts.branch)
        .unwrap_err()
        .to_string();
    assert!(err.contains("At least one ticket ID or slug is required"));
}

#[test]
fn find_ticket_commits_ambiguous_slug_fails() {
    let mut ts = TestServer::new();
    let root = ts.server.repo_root.clone();
    ts.insert_ticket(mk_ticket(
        "uuid-a",
        "dup",
        &ts.branch,
        "todo",
        root.join("work/a.task.md"),
    ));
    ts.insert_ticket(mk_ticket(
        "uuid-b",
        "dup",
        &ts.branch,
        "todo",
        root.join("work/b.task.md"),
    ));

    let err = dispatch_tool(
        &ts.server,
        "find_ticket_commits",
        &json!({ "id": "dup" }),
        &ts.branch,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("Ambiguous slug"));
}

#[test]
fn get_status_returns_status() {
    let mut ts = TestServer::new();
    ts.insert_ticket(mk_ticket(
        "uuid-1",
        "task-1",
        &ts.branch,
        "done",
        ts.server.repo_root.join("work/task-1.task.md"),
    ));

    let result = dispatch_tool(
        &ts.server,
        "get_status",
        &json!({ "id": "uuid-1" }),
        &ts.branch,
    )
    .expect("get status");

    assert_eq!(result["status"], "done");
}

#[test]
fn list_milestones_returns_milestones_only() {
    let mut ts = TestServer::new();
    let root = ts.server.repo_root.clone();
    let mut milestone = mk_ticket(
        "ms-1",
        "milestone-1",
        &ts.branch,
        "todo",
        root.join("work/milestone-1.task.md"),
    );
    milestone.is_milestone = true;
    ts.insert_ticket(milestone);
    ts.insert_ticket(mk_ticket(
        "task-1",
        "task-1",
        &ts.branch,
        "todo",
        root.join("work/task-1.task.md"),
    ));

    let result = dispatch_tool(&ts.server, "list_milestones", &json!({}), &ts.branch)
        .expect("list milestones");

    let milestones = result["milestones"].as_array().unwrap();
    assert_eq!(milestones.len(), 1);
    assert_eq!(milestones[0]["slug"], "milestone-1");
    assert_eq!(milestones[0]["path"], "work/milestone-1.task.md");
    assert_eq!(
        milestones[0]["full_path"],
        root.join("work/milestone-1.task.md")
            .to_string_lossy()
            .into_owned()
    );
}

#[test]
fn thread_show_includes_path_and_full_path() {
    use std::fs;
    use std::process::Command;

    let mut ts = TestServer::new();
    let root = ts.server.repo_root.clone();

    Command::new("git")
        .args(["init", "-q", "-b", "main"])
        .current_dir(&root)
        .output()
        .expect("git init");
    Command::new("git")
        .args(["config", "user.name", "Test"])
        .current_dir(&root)
        .output()
        .expect("git config name");
    Command::new("git")
        .args(["config", "user.email", "test@example.com"])
        .current_dir(&root)
        .output()
        .expect("git config email");

    fs::create_dir_all(root.join("work")).expect("work dir");
    let ticket_path = root.join("work/task-1.task.md");
    fs::write(
        &ticket_path,
        "---\nid: uuid-1\nslug: task-1\nstatus: todo\ntitle: Thread ticket\n\
         created_at: '2026-06-12T00:00:00Z'\nupdated_at: '2026-06-12T00:00:00Z'\n---\n\n",
    )
    .expect("write ticket");
    Command::new("git")
        .args(["add", "work/task-1.task.md"])
        .current_dir(&root)
        .output()
        .expect("git add");
    Command::new("git")
        .args(["commit", "-q", "-m", "task-1: create ticket"])
        .current_dir(&root)
        .output()
        .expect("git commit");

    ts.insert_ticket(mk_ticket(
        "uuid-1",
        "task-1",
        &ts.branch,
        "todo",
        ticket_path,
    ));

    let result = dispatch_tool(
        &ts.server,
        "thread_show",
        &json!({ "id": "uuid-1" }),
        &ts.branch,
    )
    .expect("thread_show");

    let expected_full = root
        .join("work/task-1.task.md")
        .to_string_lossy()
        .into_owned();
    assert_eq!(result["path"], "work/task-1.task.md");
    assert_eq!(result["full_path"], expected_full);
    assert_eq!(result["file_path"], expected_full);
}
