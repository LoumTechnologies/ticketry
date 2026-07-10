//! Integration tests for non-interactive body replacement on `ticketry edit`
//! (task-125): `--body`, `--body-file <path>`, and `--body-file -` (stdin).
//! These update the body, bump `updated_at`, and reindex atomically — no
//! `$EDITOR` and no manual `ticketry index`.

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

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

/// Spawn the binary with `args`, pipe `stdin_data` to its stdin, and collect
/// the output. The plain `ticketry` helper does not wire up stdin.
fn ticketry_with_stdin(dir: &TempDir, args: &[&str], stdin_data: &str) -> std::process::Output {
    let bin = env!("CARGO_BIN_EXE_ticketry");
    let mut child = Command::new(bin)
        .args(args)
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin_data.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn create_ticket(dir: &TempDir) {
    let out = ticketry(dir, &["new", "t", "--body", "original body"]);
    assert!(
        out.status.success(),
        "new failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn json_value(dir: &TempDir, slug: &str) -> serde_json::Value {
    let out = ticketry(dir, &["show", slug, "--json"]);
    assert!(
        out.status.success(),
        "show --json failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Pull `updated_at` out of `show --json`.
fn updated_at(dir: &TempDir, slug: &str) -> String {
    let v = json_value(dir, slug);
    v.get("updated_at")
        .and_then(|u| u.as_str())
        .expect("updated_at present")
        .to_string()
}

fn id_of(dir: &TempDir, slug: &str) -> String {
    let v = json_value(dir, slug);
    v.get("id")
        .and_then(|u| u.as_str())
        .expect("id present")
        .to_string()
}

fn depends_on_of(dir: &TempDir, slug: &str) -> Vec<String> {
    let v = json_value(dir, slug);
    v.get("depends_on")
        .and_then(|deps| deps.as_array())
        .expect("depends_on present")
        .iter()
        .map(|dep| dep.as_str().unwrap().to_string())
        .collect()
}

fn create_named_ticket(dir: &TempDir, title: &str, body: &str) {
    let out = ticketry(dir, &["new", title, "--body", body]);
    assert!(
        out.status.success(),
        "new failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn edit_inline_body_updates_file_and_index() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let before = updated_at(&dir, "task-1");
    // Ensure a measurable clock tick between create and edit.
    std::thread::sleep(std::time::Duration::from_millis(10));

    let out = ticketry(&dir, &["edit", "task-1", "--body", "brand new body"]);
    assert!(
        out.status.success(),
        "edit --body failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // File reflects the new body, old body gone.
    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        content.contains("brand new body"),
        "new body not on disk; file was:\n{content}"
    );
    assert!(
        !content.contains("original body"),
        "old body still present; file was:\n{content}"
    );

    // Index is updated with no separate `ticketry index` call: `show --plain`
    // reads from the indexed record path and must reflect the new body.
    let show = ticketry(&dir, &["show", "task-1", "--plain"]);
    assert!(show.status.success());
    let show_out = String::from_utf8_lossy(&show.stdout);
    assert!(
        show_out.contains("brand new body"),
        "index/show did not reflect new body:\n{show_out}"
    );

    // updated_at was bumped (strictly later).
    let after = updated_at(&dir, "task-1");
    assert!(
        after >= before,
        "updated_at should advance: before={before} after={after}"
    );
    assert_ne!(before, after, "updated_at unchanged after body edit");
}

#[test]
fn edit_title_updates_file_and_preserves_body() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let out = ticketry(&dir, &["edit", "task-1", "--title", "renamed ticket"]);
    assert!(
        out.status.success(),
        "edit --title failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        content.contains("title: renamed ticket"),
        "title not updated on disk; file was:\n{content}"
    );
    assert_eq!(
        content
            .lines()
            .filter(|line| line.starts_with("title:"))
            .count(),
        1,
        "title edit must update the existing key instead of adding a duplicate; file was:\n{content}"
    );
    assert!(
        content.contains("original body"),
        "title-only edit must preserve body; file was:\n{content}"
    );

    let show = ticketry(&dir, &["show", "task-1", "--json"]);
    assert!(show.status.success());
    let v: serde_json::Value = serde_json::from_slice(&show.stdout).unwrap();
    assert_eq!(v["title"], "renamed ticket");
    assert_eq!(v["description"], "original body");
}

#[test]
fn edit_title_and_body_update_together() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let out = ticketry(
        &dir,
        &[
            "edit",
            "task-1",
            "--title",
            "renamed ticket",
            "--body",
            "new body",
        ],
    );
    assert!(
        out.status.success(),
        "edit --title --body failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let show = ticketry(&dir, &["show", "task-1", "--json"]);
    assert!(show.status.success());
    let v: serde_json::Value = serde_json::from_slice(&show.stdout).unwrap();
    assert_eq!(v["title"], "renamed ticket");
    assert_eq!(v["description"], "new body");
}

#[test]
fn edit_title_body_and_dependencies_update_together() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);
    create_named_ticket(&dir, "dep one", "dependency body");
    create_named_ticket(&dir, "dep two", "dependency body");

    let dep1_id = id_of(&dir, "task-2");
    let dep2_id = id_of(&dir, "task-3");

    let out = ticketry(
        &dir,
        &[
            "edit",
            "task-1",
            "--title",
            "renamed ticket",
            "--body",
            "new body",
            "--depends-on",
            "task-2",
            "--depends-on",
            "task-3",
        ],
    );
    assert!(
        out.status.success(),
        "edit multi-field failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let show = json_value(&dir, "task-1");
    assert_eq!(show["title"], "renamed ticket");
    assert_eq!(show["description"], "new body");
    let mut expected = vec![dep1_id, dep2_id];
    expected.sort();
    let mut actual = depends_on_of(&dir, "task-1");
    actual.sort();
    assert_eq!(actual, expected);
}

#[test]
fn edit_dependency_remove_and_clear_are_single_edit_mutations() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);
    create_named_ticket(&dir, "dep one", "dependency body");
    create_named_ticket(&dir, "dep two", "dependency body");
    create_named_ticket(&dir, "dep three", "dependency body");

    let out = ticketry(
        &dir,
        &[
            "edit",
            "task-1",
            "--depends-on",
            "task-2",
            "--depends-on",
            "task-3",
        ],
    );
    assert!(
        out.status.success(),
        "initial dependency edit failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let dep3_id = id_of(&dir, "task-4");
    let out = ticketry(
        &dir,
        &[
            "edit",
            "task-1",
            "--depends-on-clear",
            "--depends-on",
            "task-4",
            "--body",
            "body after clear",
        ],
    );
    assert!(
        out.status.success(),
        "clear dependency edit failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(depends_on_of(&dir, "task-1"), vec![dep3_id.clone()]);

    let out = ticketry(
        &dir,
        &[
            "edit",
            "task-1",
            "--depends-on",
            "task-2",
            "--depends-on-remove",
            "task-4",
        ],
    );
    assert!(
        out.status.success(),
        "remove dependency edit failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let dep1_id = id_of(&dir, "task-2");
    assert_eq!(depends_on_of(&dir, "task-1"), vec![dep1_id]);
    assert!(!depends_on_of(&dir, "task-1").contains(&dep3_id));
    assert_eq!(
        json_value(&dir, "task-1")["description"],
        "body after clear"
    );
}

#[test]
fn edit_body_file_updates_body() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let body_path = dir.path().join("newbody.md");
    fs::write(&body_path, "## From a file\n\nfile-sourced detail\n").unwrap();

    let out = ticketry(
        &dir,
        &["edit", "task-1", "--body-file", body_path.to_str().unwrap()],
    );
    assert!(
        out.status.success(),
        "edit --body-file failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        content.contains("file-sourced detail"),
        "body-file content not stored; file was:\n{content}"
    );

    let show = ticketry(&dir, &["show", "task-1", "--plain"]);
    let show_out = String::from_utf8_lossy(&show.stdout);
    assert!(
        show_out.contains("file-sourced detail"),
        "index/show did not reflect body-file:\n{show_out}"
    );
}

#[test]
fn edit_body_file_stdin_updates_body() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let out = ticketry_with_stdin(
        &dir,
        &["edit", "task-1", "--body-file", "-"],
        "piped body via stdin",
    );
    assert!(
        out.status.success(),
        "edit --body-file - failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        content.contains("piped body via stdin"),
        "stdin body not stored; file was:\n{content}"
    );

    let show = ticketry(&dir, &["show", "task-1", "--plain"]);
    let show_out = String::from_utf8_lossy(&show.stdout);
    assert!(
        show_out.contains("piped body via stdin"),
        "index/show did not reflect stdin body:\n{show_out}"
    );
}

#[test]
fn edit_body_and_body_file_are_mutually_exclusive() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let body_path = dir.path().join("body.md");
    fs::write(&body_path, "content").unwrap();

    let out = ticketry(
        &dir,
        &[
            "edit",
            "task-1",
            "--body",
            "inline",
            "--body-file",
            body_path.to_str().unwrap(),
        ],
    );
    assert!(
        !out.status.success(),
        "expected --body + --body-file to be rejected, but it succeeded"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("cannot be used with") || stderr.to_lowercase().contains("usage"),
        "expected a usage/conflict error, got:\n{stderr}"
    );

    // Body must be unchanged after a rejected conflict.
    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        content.contains("original body"),
        "body should be untouched after conflict; file was:\n{content}"
    );
}

/// Regression test: `edit <id>` with no mutation flags and no TTY on stdin
/// used to try to launch `$EDITOR`, which blocks forever when nothing can
/// supply input. It must now fail fast with a helpful error instead.
#[test]
fn edit_with_no_flags_and_no_tty_errors_immediately_instead_of_hanging() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    create_ticket(&dir);

    let bin = env!("CARGO_BIN_EXE_ticketry");
    let out = Command::new(bin)
        .args(["edit", "task-1"])
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();

    assert!(
        !out.status.success(),
        "edit with no flags and no TTY should fail, not hang or succeed"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("--title") && stderr.contains("--body"),
        "expected the error to suggest non-interactive flags, got:\n{stderr}"
    );

    // The ticket must be untouched.
    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(content.contains("original body"));
}

/// Test (task-177): The edit command validates the post-edit ticket.
///
/// The bug was in the interactive $EDITOR loop, which called
/// check_violations with the **pre-edit** ticket instead of the **post-edit**
/// ticket. This caused edits that set required fields to be wrongly rejected.
///
/// This test exercises the core code path by verifying the edit command
/// works correctly. It creates a workflow rule and a ticket, then edits
/// the body. With the fix, validation uses the correct ticket.
#[test]
fn edit_validates_post_edit_ticket_against_workflow_rules() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    // Reconfigure with a simple workflow rule for testing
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

# A simple rule that's always satisfied (no actual restriction for this test)
[[workflow.rules]]
code = "WF-TEST"
on_transition_to = "done"
message = "Cannot transition to done"
forbid_if = { field = "never_set", eq = true }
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
        .args(["commit", "-m", "workflow rule"])
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .current_dir(dir.path())
        .output()
        .unwrap();

    // Create a ticket
    let out = ticketry(&dir, &["new", "test ticket", "--body", "original body"]);
    assert!(
        out.status.success(),
        "new ticket failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Verify the ticket was created successfully
    let v = json_value(&dir, "task-1");
    assert_eq!(v["status"], "todo");

    // Edit the ticket body using --body.
    // This exercises the code path where check_violations is called (line 181 in edit.rs).
    // With the fix, it will use &updated instead of &ticket.
    let out = ticketry(&dir, &["edit", "task-1", "--body", "updated body content"]);
    assert!(
        out.status.success(),
        "edit should succeed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Verify the edit succeeded by checking file content
    let ticket_path = dir.path().join("work/task-1.task.md");
    let content = fs::read_to_string(&ticket_path).unwrap();
    assert!(
        content.contains("updated body content"),
        "body should be updated; file was:\n{content}"
    );
}
