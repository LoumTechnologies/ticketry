//! Integration tests for applying the default-type body template to the
//! implicit `task` ticket type (task-121).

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

fn write_task_template(dir: &TempDir, body: &str) {
    let templates = dir.path().join(".ticketry/templates");
    fs::create_dir_all(&templates).unwrap();
    fs::write(templates.join("task.md"), body).unwrap();
}

/// The whole point of task-121: with no `[[ticket_types]]` declared (implicit
/// default type), `ticketry new` must apply `.ticketry/templates/task.md`.
#[test]
fn new_applies_default_task_template_with_no_ticket_types() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    write_task_template(&dir, "## Context\n\n## Approach\n");

    let out = ticketry(&dir, &["new", "Implement thing"]);
    assert!(
        out.status.success(),
        "new failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        content.contains("## Context"),
        "template not applied; body was:\n{content}"
    );
    assert!(
        content.contains("## Approach"),
        "template not fully applied; body was:\n{content}"
    );
}

/// Template variables are substituted in the applied template body.
#[test]
fn new_substitutes_template_variables() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    write_task_template(&dir, "# {{title}} ({{slug}})\n\n## Context\n");

    let out = ticketry(&dir, &["new", "My Title"]);
    assert!(
        out.status.success(),
        "new failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        content.contains("# My Title (task-1)"),
        "variables not substituted; body was:\n{content}"
    );
}

/// Without a template file present, `new` still works and produces an empty
/// body (no crash, no `default.md` fallback surprises).
#[test]
fn new_works_without_template_file() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let out = ticketry(&dir, &["new", "No template here"]);
    assert!(
        out.status.success(),
        "new failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let path = dir.path().join("work/task-1.task.md");
    assert!(path.exists(), "ticket file was not created");
    let content = fs::read_to_string(&path).unwrap();
    assert!(!content.contains("## Context"));
}
