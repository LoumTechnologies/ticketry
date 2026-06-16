/// Integration tests for workflow rule enforcement in `ticketry fix --staged`.
use std::fs;
use std::path::Path;
use std::process::Command;

fn temp_repo() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let repo = dir.path().join("repo");
    fs::create_dir(&repo).unwrap();

    git(&repo, &["init", "-b", "master"]);
    git(&repo, &["config", "user.name", "Test Human"]);
    git(&repo, &["config", "user.email", "human@test.com"]);

    (dir, repo)
}

fn git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(repo)
        .output()
        .expect("git command");
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        panic!("git {:?} failed: {stderr}", args);
    }
}

fn write_config(repo: &Path, extra_rules: &str) {
    let content = format!(
        r#"[statuses]
list = ["todo", "done"]
default = "todo"

[ticket]
id_prefix = "task"
milestone_prefix = "milestone"
default_location = "work"

[workflow]
{extra_rules}
"#
    );
    fs::write(repo.join(".ticketry.toml"), content).unwrap();
}

fn create_ticket(repo: &Path, slug: &str, status: &str, id: &str) {
    let work = repo.join("work");
    fs::create_dir_all(&work).unwrap();

    let path = work.join(format!("{slug}.task.md"));
    let content = format!(
        "---\nid: {id}\nslug: {slug}\nstatus: {status}\ntitle: Test ticket\n\
         created_at: '2026-06-12T00:00:00Z'\nupdated_at: '2026-06-12T00:00:00Z'\n---\n\n"
    );
    fs::write(&path, content).unwrap();

    git(repo, &["add", &format!("work/{slug}.task.md")]);
    git(repo, &["commit", "-m", &format!("{slug}: create ticket")]);
}

fn ticketry(repo: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ticketry"))
        .args(args)
        .current_dir(repo)
        .output()
        .expect("ticketry command")
}

fn set_ticket_status(repo: &Path, slug: &str, status: &str) {
    let file_path = format!("work/{slug}.task.md");
    let abs = repo.join(&file_path);
    let mut content = fs::read_to_string(&abs).unwrap();
    content = content.replace("status: todo", &format!("status: {status}"));
    fs::write(&abs, content).unwrap();
    git(repo, &["add", &file_path]);
}

#[test]
fn staged_fix_blocks_error_severity_rule_violation() {
    let (_dir, repo) = temp_repo();
    write_config(
        &repo,
        r#"
[[workflow.rules]]
code = "ASSIGNEE_REQUIRED"
on_transition_to = "done"
message = "assignee must be set before marking done"
require = { field = "assignee", present = true }
"#,
    );
    create_ticket(
        &repo,
        "task-1",
        "todo",
        "aaaaaaaa-0000-0000-0000-000000000001",
    );

    set_ticket_status(&repo, "task-1", "done");

    let out = ticketry(&repo, &["fix", "--staged"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(
        !out.status.success(),
        "expected non-zero exit, stderr={stderr}"
    );
    assert!(stderr.contains("error[ASSIGNEE_REQUIRED]"));
    assert!(stderr.contains("work/task-1.task.md"));
    assert!(stderr.contains("assignee must be set before marking done"));
}

#[test]
fn staged_fix_allows_warning_severity_rule_violation() {
    let (_dir, repo) = temp_repo();
    write_config(
        &repo,
        r#"
[[workflow.rules]]
code = "ASSIGNEE_RECOMMENDED"
on_transition_to = "done"
message = "assignee should be set before marking done"
severity = "warn"
require = { field = "assignee", present = true }
"#,
    );
    create_ticket(
        &repo,
        "task-1",
        "todo",
        "aaaaaaaa-0000-0000-0000-000000000001",
    );

    set_ticket_status(&repo, "task-1", "done");

    let out = ticketry(&repo, &["fix", "--staged"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(
        out.status.success(),
        "warning should not block, stderr={stderr}"
    );
    assert!(stderr.contains("warning[ASSIGNEE_RECOMMENDED]"));
    assert!(stderr.contains("work/task-1.task.md"));
}

#[test]
fn staged_fix_skips_non_ticket_markdown_files() {
    let (_dir, repo) = temp_repo();
    write_config(
        &repo,
        r#"
[[workflow.rules]]
code = "ASSIGNEE_REQUIRED"
on_transition_to = "done"
message = "assignee must be set before marking done"
require = { field = "assignee", present = true }
"#,
    );
    create_ticket(
        &repo,
        "task-1",
        "todo",
        "aaaaaaaa-0000-0000-0000-000000000001",
    );

    fs::write(repo.join("README.md"), "# docs\n").unwrap();
    git(&repo, &["add", "README.md"]);

    let out = ticketry(&repo, &["fix", "--staged"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(
        out.status.success(),
        "non-ticket files should be skipped, stderr={stderr}"
    );
    assert!(!stderr.contains("ASSIGNEE_REQUIRED"));
}

#[test]
fn staged_fix_is_noop_without_workflow_rules() {
    let (_dir, repo) = temp_repo();
    write_config(&repo, "");
    create_ticket(
        &repo,
        "task-1",
        "todo",
        "aaaaaaaa-0000-0000-0000-000000000001",
    );

    set_ticket_status(&repo, "task-1", "done");

    let out = ticketry(&repo, &["fix", "--staged"]);
    assert!(out.status.success());
}
