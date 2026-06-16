//! Integration tests for decision entity commands (task-14).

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
doc_prefix = "doc"
decision_prefix = "decision"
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

#[test]
fn decision_new_creates_decision_md_file_with_ticket_type() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let out = ticketry(&dir, &["decision", "new", "Use SQLite for indexing"]);
    assert!(
        out.status.success(),
        "decision new failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Created decision decision-1"));
    assert!(stdout.contains("work/decision-1.decision.md"));

    let content = fs::read_to_string(dir.path().join("work/decision-1.decision.md")).unwrap();
    assert!(content.contains("ticket_type: decision"));
    assert!(content.contains("title: Use SQLite for indexing"));
    assert!(content.contains("## Context"));
    assert!(content.contains("## Decision"));
    assert!(content.contains("## Consequences"));
}

#[test]
fn decision_new_no_template_creates_empty_body() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let out = ticketry(&dir, &["decision", "new", "Minimal ADR", "--no-template"]);
    assert!(out.status.success());

    let content = fs::read_to_string(dir.path().join("work/decision-1.decision.md")).unwrap();
    assert!(!content.contains("## Context"));
    let body = content.split("---\n\n").nth(1).unwrap_or("");
    assert!(body.trim().is_empty());
}

#[test]
fn decision_list_and_show_display_created_decision() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    ticketry(&dir, &["decision", "new", "Store tickets as markdown"]);

    let list = ticketry(&dir, &["decision", "list"]);
    assert!(list.status.success());
    let list_out = String::from_utf8_lossy(&list.stdout);
    assert!(list_out.contains("decision-1"));
    assert!(list_out.contains("Store tickets as markdown"));

    let show = ticketry(&dir, &["decision", "show", "decision-1", "--plain"]);
    assert!(show.status.success());
    let show_out = String::from_utf8_lossy(&show.stdout);
    assert!(show_out.contains("type: decision"));
    assert!(show_out.contains("title: Store tickets as markdown"));
    assert!(show_out.contains("slug: decision-1"));
}

#[test]
fn decision_update_changes_title_and_body() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    ticketry(
        &dir,
        &["decision", "new", "Original title", "--no-template"],
    );

    let update_title = ticketry(
        &dir,
        &[
            "decision",
            "update",
            "decision-1",
            "--title",
            "Revised title",
        ],
    );
    assert!(
        update_title.status.success(),
        "update title failed: {}",
        String::from_utf8_lossy(&update_title.stderr)
    );

    let update_body = ticketry(
        &dir,
        &[
            "decision",
            "update",
            "decision-1",
            "--body",
            "We chose markdown because it diffs well in git.",
        ],
    );
    assert!(
        update_body.status.success(),
        "update body failed: {}",
        String::from_utf8_lossy(&update_body.stderr)
    );

    let show = ticketry(&dir, &["decision", "show", "decision-1", "--plain"]);
    let show_out = String::from_utf8_lossy(&show.stdout);
    assert!(show_out.contains("title: Revised title"));
    assert!(show_out.contains("We chose markdown because it diffs well in git."));
}

#[test]
fn decision_show_rejects_non_decision_ticket() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    ticketry(&dir, &["new", "Regular task"]);

    let show = ticketry(&dir, &["decision", "show", "task-1"]);
    assert!(!show.status.success());
    let stderr = String::from_utf8_lossy(&show.stderr);
    assert!(stderr.contains("not a decision entity"));
}
