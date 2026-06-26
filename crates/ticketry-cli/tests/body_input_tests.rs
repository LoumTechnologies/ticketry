//! Integration tests for supplying a ticket body at creation time
//! (task-120): `--body`, `--body-file <path>`, and `--body-file -` (stdin).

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

fn write_task_template(dir: &TempDir, body: &str) {
    let templates = dir.path().join(".ticketry/templates");
    fs::create_dir_all(&templates).unwrap();
    fs::write(templates.join("task.md"), body).unwrap();
}

#[test]
fn new_with_inline_body() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let out = ticketry(&dir, &["new", "t", "--body", "hello world"]);
    assert!(
        out.status.success(),
        "new failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        content.contains("hello world"),
        "inline body not stored; body was:\n{content}"
    );
}

#[test]
fn new_with_body_file() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let body_path = dir.path().join("body.md");
    fs::write(&body_path, "## From a file\n\nsome detail\n").unwrap();

    let out = ticketry(
        &dir,
        &["new", "t", "--body-file", body_path.to_str().unwrap()],
    );
    assert!(
        out.status.success(),
        "new failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        content.contains("## From a file"),
        "file body not stored; body was:\n{content}"
    );
    assert!(
        content.contains("some detail"),
        "file body not fully stored; body was:\n{content}"
    );
}

#[test]
fn new_with_body_file_dash_reads_stdin() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let out = ticketry_with_stdin(
        &dir,
        &["new", "t", "--body-file", "-"],
        "## Piped body\n\nstreamed in one shot\n",
    );
    assert!(
        out.status.success(),
        "new failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        content.contains("## Piped body"),
        "stdin body not stored; body was:\n{content}"
    );
    assert!(
        content.contains("streamed in one shot"),
        "stdin body not fully stored; body was:\n{content}"
    );
}

#[test]
fn new_body_and_body_file_are_mutually_exclusive() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let body_path = dir.path().join("body.md");
    fs::write(&body_path, "content").unwrap();

    let out = ticketry(
        &dir,
        &[
            "new",
            "t",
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
}

#[test]
fn explicit_body_suppresses_template() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    write_task_template(&dir, "## Context\n\n## Approach\n");

    let out = ticketry(&dir, &["new", "t", "--body", "custom"]);
    assert!(
        out.status.success(),
        "new failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        content.contains("custom"),
        "explicit body missing; body was:\n{content}"
    );
    assert!(
        !content.contains("## Context"),
        "template should be suppressed by explicit body; body was:\n{content}"
    );
}
