//! Integration tests for documentation entity commands (task-13).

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
fn doc_new_creates_doc_md_file_with_ticket_type() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let out = ticketry(&dir, &["doc", "new", "Architecture overview"]);
    assert!(
        out.status.success(),
        "doc new failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Created doc doc-1"));
    assert!(stdout.contains("work/doc-1.doc.md"));

    let content = fs::read_to_string(dir.path().join("work/doc-1.doc.md")).unwrap();
    assert!(content.contains("ticket_type: doc"));
    assert!(content.contains("title: Architecture overview"));
}

#[test]
fn doc_list_and_show_display_created_doc() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    ticketry(&dir, &["doc", "new", "Runbook"]);

    let list = ticketry(&dir, &["doc", "list"]);
    assert!(list.status.success());
    let list_out = String::from_utf8_lossy(&list.stdout);
    assert!(list_out.contains("doc-1"));
    assert!(list_out.contains("Runbook"));

    let show = ticketry(&dir, &["doc", "show", "doc-1", "--plain"]);
    assert!(show.status.success());
    let show_out = String::from_utf8_lossy(&show.stdout);
    assert!(show_out.contains("type: doc"));
    assert!(show_out.contains("title: Runbook"));
    assert!(show_out.contains("slug: doc-1"));
}

#[test]
fn doc_update_changes_title_and_body() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    ticketry(&dir, &["doc", "new", "Original title"]);

    let update_title = ticketry(
        &dir,
        &["doc", "update", "doc-1", "--title", "Revised title"],
    );
    assert!(
        update_title.status.success(),
        "update title failed: {}",
        String::from_utf8_lossy(&update_title.stderr)
    );

    let update_body = ticketry(
        &dir,
        &[
            "doc",
            "update",
            "doc-1",
            "--body",
            "First paragraph.\nSecond line.",
        ],
    );
    assert!(
        update_body.status.success(),
        "update body failed: {}",
        String::from_utf8_lossy(&update_body.stderr)
    );

    let show = ticketry(&dir, &["doc", "show", "doc-1", "--plain"]);
    let show_out = String::from_utf8_lossy(&show.stdout);
    assert!(show_out.contains("title: Revised title"));
    assert!(show_out.contains("First paragraph."));
    assert!(show_out.contains("Second line."));
}

#[test]
fn doc_show_rejects_non_doc_ticket() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    ticketry(&dir, &["new", "Regular task"]);

    let show = ticketry(&dir, &["doc", "show", "task-1"]);
    assert!(!show.status.success());
    let stderr = String::from_utf8_lossy(&show.stderr);
    assert!(stderr.contains("not a doc entity"));
}
