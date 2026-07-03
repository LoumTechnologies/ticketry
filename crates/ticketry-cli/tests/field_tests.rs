//! Integration tests for `ticketry field <id> <key> [value]`: get/set/unset
//! arbitrary custom YAML frontmatter fields (e.g. assigning a ticket to a
//! specific model with `preferred-model`).

use std::fs;
use std::process::Command;

use tempfile::TempDir;

fn init_repo(dir: &TempDir) {
    Command::new("git")
        .args(["init", "-b", "main"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    fs::write(
        dir.path().join(".ticketry.toml"),
        r#"
[statuses]
list = ["todo", "done"]
default = "todo"

[ticket]
id_prefix = "task"
milestone_prefix = "milestone"
default_location = "work"
"#,
    )
    .unwrap();
    fs::create_dir_all(dir.path().join("work")).unwrap();
    Command::new("git")
        .args(["add", "."])
        .current_dir(dir.path())
        .output()
        .unwrap();
    Command::new("git")
        .args(["commit", "-m", "init", "--allow-empty"])
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .current_dir(dir.path())
        .output()
        .unwrap();
}

fn ticketry(dir: &TempDir, args: &[&str]) -> std::process::Output {
    let bin = env!("CARGO_BIN_EXE_ticketry");
    Command::new(bin)
        .args(args)
        .current_dir(dir.path())
        .output()
        .unwrap()
}

fn create_ticket(dir: &TempDir) {
    let out = ticketry(dir, &["new", "t"]);
    assert!(
        out.status.success(),
        "new failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn field_get_on_unset_field_prints_dash() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let out = ticketry(&dir, &["field", "task-1", "preferred-model"]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.trim(), "preferred-model: -");
}

#[test]
fn field_set_then_get_round_trips() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let set = ticketry(&dir, &["field", "task-1", "preferred-model", "opus"]);
    assert!(
        set.status.success(),
        "field set failed: {}",
        String::from_utf8_lossy(&set.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        content.contains("preferred-model: opus"),
        "frontmatter missing custom field; file was:\n{content}"
    );

    let get = ticketry(&dir, &["field", "task-1", "preferred-model"]);
    assert!(get.status.success());
    assert_eq!(
        String::from_utf8_lossy(&get.stdout).trim(),
        "preferred-model: opus"
    );

    // Index reflects the field too, so `-f`/`-c` can see it without a manual reindex.
    let list = ticketry(
        &dir,
        &["list", "-f", "preferred-model=opus", "-c", "slug", "--json"],
    );
    assert!(
        list.status.success(),
        "list -f failed: {}",
        String::from_utf8_lossy(&list.stderr)
    );
    assert!(String::from_utf8_lossy(&list.stdout).contains("task-1"));
}

#[test]
fn field_set_on_milestone_member_does_not_reintroduce_legacy_milestones() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let ms = ticketry(&dir, &["milestone", "new", "Release"]);
    assert!(
        ms.status.success(),
        "milestone new failed: {}",
        String::from_utf8_lossy(&ms.stderr)
    );
    let ms_out = String::from_utf8_lossy(&ms.stdout);
    let ms_slug = ms_out
        .split_whitespace()
        .nth(2)
        .expect("milestone slug in output")
        .to_string();

    let new = ticketry(&dir, &["new", "Work item", "-m", &ms_slug]);
    assert!(
        new.status.success(),
        "new -m failed: {}",
        String::from_utf8_lossy(&new.stderr)
    );

    let task_path = dir.path().join("work/task-1.task.md");
    let before = fs::read_to_string(&task_path).unwrap();
    assert!(
        before.contains("relations:") && before.contains("contains:"),
        "test setup should use canonical membership: {before}"
    );
    assert!(
        !before.contains("milestones:"),
        "test setup should not start with legacy milestones: {before}"
    );

    let set = ticketry(&dir, &["field", "task-1", "preferred-model", "opus"]);
    assert!(
        set.status.success(),
        "field set failed: {}",
        String::from_utf8_lossy(&set.stderr)
    );

    let after = fs::read_to_string(&task_path).unwrap();
    assert!(after.contains("preferred-model: opus"));
    assert!(after.contains("relations:") && after.contains("contains:"));
    assert!(
        !after.contains("milestones:"),
        "field set must not reintroduce legacy milestones: {after}"
    );
}

#[test]
fn field_get_json_emits_key_value_object() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);
    ticketry(&dir, &["field", "task-1", "preferred-model", "opus"]);

    let out = ticketry(&dir, &["field", "task-1", "preferred-model", "--json"]);
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["key"], "preferred-model");
    assert_eq!(v["value"], "opus");
}

#[test]
fn field_unset_removes_field_from_frontmatter() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);
    ticketry(&dir, &["field", "task-1", "preferred-model", "opus"]);

    let unset = ticketry(&dir, &["field", "task-1", "preferred-model", "--unset"]);
    assert!(
        unset.status.success(),
        "field --unset failed: {}",
        String::from_utf8_lossy(&unset.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        !content.contains("preferred-model"),
        "field should be gone after --unset; file was:\n{content}"
    );

    let get = ticketry(&dir, &["field", "task-1", "preferred-model"]);
    assert!(get.status.success());
    assert_eq!(
        String::from_utf8_lossy(&get.stdout).trim(),
        "preferred-model: -"
    );
}

#[test]
fn field_refuses_built_in_frontmatter_keys() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let built_in_keys = [
        "id",
        "slug",
        "status",
        "is_milestone",
        "title",
        "milestones",
        "relations",
        "depends_on",
        "acceptance_criteria",
        "plan",
        "notes",
        "final_summary",
        "references",
        "ticket_type",
        "type",
        "created_at",
        "updated_at",
        "branch",
        "author",
        "path",
        "full_path",
        "file",
    ];

    for key in built_in_keys {
        let out = ticketry(&dir, &["field", "task-1", key, "new-value"]);
        assert!(
            !out.status.success(),
            "field should reject built-in key {key}"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("built-in ticket field")
                || stderr.contains("derived by ticketry")
                || stderr.contains("cannot be managed with `ticketry field`"),
            "error for {key} should explain the field is reserved: {stderr}"
        );
    }

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert_eq!(
        content.matches("title:").count(),
        1,
        "title must not be duplicated:\n{content}"
    );
    assert!(
        !content.contains("full_path: new-value"),
        "derived fields must not be written:\n{content}"
    );
}

#[test]
fn field_priority_set_then_get_round_trips() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let set = ticketry(&dir, &["field", "task-1", "priority", "high"]);
    assert!(
        set.status.success(),
        "field set priority failed: {}",
        String::from_utf8_lossy(&set.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        content.contains("priority: high"),
        "frontmatter missing priority field; file was:\n{content}"
    );
    assert_eq!(content.matches("priority:").count(), 1);

    let get = ticketry(&dir, &["field", "task-1", "priority"]);
    assert!(get.status.success());
    assert_eq!(
        String::from_utf8_lossy(&get.stdout).trim(),
        "priority: high"
    );

    let list = ticketry(
        &dir,
        &["list", "-f", "priority=high", "-c", "slug", "--json"],
    );
    assert!(
        list.status.success(),
        "list -f failed: {}",
        String::from_utf8_lossy(&list.stderr)
    );
    assert!(String::from_utf8_lossy(&list.stdout).contains("task-1"));
}

#[test]
fn field_priority_rejects_unknown_value() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let out = ticketry(&dir, &["field", "task-1", "priority", "urgent"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("critical, high, medium, low"),
        "error should list valid priority values: {stderr}"
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        !content.contains("priority:"),
        "invalid priority must not be written: {content}"
    );
}

#[test]
fn field_priority_unset_removes_field() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);
    ticketry(&dir, &["field", "task-1", "priority", "critical"]);

    let unset = ticketry(&dir, &["field", "task-1", "priority", "--unset"]);
    assert!(
        unset.status.success(),
        "field --unset priority failed: {}",
        String::from_utf8_lossy(&unset.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        !content.contains("priority:"),
        "priority should be gone after --unset; file was:\n{content}"
    );

    let get = ticketry(&dir, &["field", "task-1", "priority"]);
    assert!(get.status.success());
    assert_eq!(String::from_utf8_lossy(&get.stdout).trim(), "priority: -");
}

#[test]
fn field_priority_get_json_emits_key_value_object() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);
    ticketry(&dir, &["field", "task-1", "priority", "medium"]);

    let out = ticketry(&dir, &["field", "task-1", "priority", "--json"]);
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["key"], "priority");
    assert_eq!(v["value"], "medium");
}

#[test]
fn field_assignee_set_then_get_round_trips() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let set = ticketry(&dir, &["field", "task-1", "assignee", "alice"]);
    assert!(
        set.status.success(),
        "field set assignee failed: {}",
        String::from_utf8_lossy(&set.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        content.contains("assignee: alice"),
        "frontmatter missing assignee field; file was:\n{content}"
    );
    assert_eq!(content.matches("assignee:").count(), 1);

    let get = ticketry(&dir, &["field", "task-1", "assignee"]);
    assert!(get.status.success());
    assert_eq!(
        String::from_utf8_lossy(&get.stdout).trim(),
        "assignee: alice"
    );
}

#[test]
fn field_assignee_rejects_empty_value() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let out = ticketry(&dir, &["field", "task-1", "assignee", "  "]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("--unset"),
        "error should point to --unset for clearing: {stderr}"
    );
}

#[test]
fn field_assignee_unset_removes_field() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);
    ticketry(&dir, &["field", "task-1", "assignee", "alice"]);

    let unset = ticketry(&dir, &["field", "task-1", "assignee", "--unset"]);
    assert!(
        unset.status.success(),
        "field --unset assignee failed: {}",
        String::from_utf8_lossy(&unset.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        !content.contains("assignee:"),
        "assignee should be gone after --unset; file was:\n{content}"
    );

    let get = ticketry(&dir, &["field", "task-1", "assignee"]);
    assert!(get.status.success());
    assert_eq!(String::from_utf8_lossy(&get.stdout).trim(), "assignee: -");
}

#[test]
fn field_labels_set_replaces_whole_list_then_get_round_trips() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let set = ticketry(&dir, &["field", "task-1", "labels", "backend, urgent"]);
    assert!(
        set.status.success(),
        "field set labels failed: {}",
        String::from_utf8_lossy(&set.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        content.contains("- backend") && content.contains("- urgent"),
        "frontmatter missing labels; file was:\n{content}"
    );

    let get = ticketry(&dir, &["field", "task-1", "labels"]);
    assert!(get.status.success());
    assert_eq!(
        String::from_utf8_lossy(&get.stdout).trim(),
        "labels: backend, urgent"
    );

    // Setting again replaces the list rather than appending.
    let replace = ticketry(&dir, &["field", "task-1", "labels", "frontend"]);
    assert!(replace.status.success());
    let get2 = ticketry(&dir, &["field", "task-1", "labels"]);
    assert_eq!(
        String::from_utf8_lossy(&get2.stdout).trim(),
        "labels: frontend"
    );
}

#[test]
fn field_labels_unset_clears_list() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);
    ticketry(&dir, &["field", "task-1", "labels", "backend,urgent"]);

    let unset = ticketry(&dir, &["field", "task-1", "labels", "--unset"]);
    assert!(
        unset.status.success(),
        "field --unset labels failed: {}",
        String::from_utf8_lossy(&unset.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        !content.contains("labels:"),
        "labels should be gone after --unset; file was:\n{content}"
    );

    let get = ticketry(&dir, &["field", "task-1", "labels"]);
    assert!(get.status.success());
    assert_eq!(String::from_utf8_lossy(&get.stdout).trim(), "labels: -");
}

#[test]
fn field_parent_id_set_by_slug_then_get_resolves_to_uuid() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir); // task-1
    create_ticket(&dir); // task-2

    let set = ticketry(&dir, &["field", "task-2", "parent_id", "task-1"]);
    assert!(
        set.status.success(),
        "field set parent_id failed: {}",
        String::from_utf8_lossy(&set.stderr)
    );

    let parent_show = ticketry(&dir, &["show", "task-1", "--json"]);
    let parent_json: serde_json::Value = serde_json::from_slice(&parent_show.stdout).unwrap();
    let parent_uuid = parent_json["id"].as_str().unwrap().to_string();

    let get = ticketry(&dir, &["field", "task-2", "parent_id"]);
    assert!(get.status.success());
    assert_eq!(
        String::from_utf8_lossy(&get.stdout).trim(),
        format!("parent_id: {parent_uuid}")
    );
}

#[test]
fn field_parent_id_rejects_self_parent() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let out = ticketry(&dir, &["field", "task-1", "parent_id", "task-1"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("own parent"),
        "error should explain self-parenting is rejected: {stderr}"
    );
}

#[test]
fn field_parent_id_rejects_cycle() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir); // task-1
    create_ticket(&dir); // task-2
    let set = ticketry(&dir, &["field", "task-2", "parent_id", "task-1"]);
    assert!(set.status.success());

    // task-1 is already an ancestor of task-2; making task-1's parent task-2
    // would create a cycle.
    let out = ticketry(&dir, &["field", "task-1", "parent_id", "task-2"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("cycle"),
        "error should mention the cycle: {stderr}"
    );
}

#[test]
fn field_parent_id_unset_detaches() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir); // task-1
    create_ticket(&dir); // task-2
    ticketry(&dir, &["field", "task-2", "parent_id", "task-1"]);

    let unset = ticketry(&dir, &["field", "task-2", "parent_id", "--unset"]);
    assert!(
        unset.status.success(),
        "field --unset parent_id failed: {}",
        String::from_utf8_lossy(&unset.stderr)
    );

    let get = ticketry(&dir, &["field", "task-2", "parent_id"]);
    assert!(get.status.success());
    assert_eq!(String::from_utf8_lossy(&get.stdout).trim(), "parent_id: -");
}

#[test]
fn field_title_error_points_to_edit_title() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let out = ticketry(&dir, &["field", "task-1", "title", "renamed"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("ticketry edit <id> --title <value>"),
        "title guidance should name edit --title: {stderr}"
    );
}
