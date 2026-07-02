/// Integration tests for workflow rule enforcement via `ticketry status`.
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

fn write_ticket(repo: &Path, slug: &str, status: &str, id: &str, assignee: Option<&str>) {
    let work = repo.join("work");
    fs::create_dir_all(&work).unwrap();

    let mut yaml = format!(
        "---\nid: {id}\nslug: {slug}\nstatus: {status}\ntitle: Test ticket\n\
         created_at: '2026-06-12T00:00:00Z'\nupdated_at: '2026-06-12T00:00:00Z'\n"
    );
    if let Some(name) = assignee {
        yaml.push_str(&format!("assignee: {name}\n"));
    }
    yaml.push_str("---\n\n");

    let path = work.join(format!("{slug}.task.md"));
    fs::write(&path, yaml).unwrap();
}

fn ticketry(repo: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ticketry"))
        .args(args)
        .current_dir(repo)
        .output()
        .expect("ticketry command")
}

fn index_repo(repo: &Path) {
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "seed tickets"]);
    let out = ticketry(repo, &["index"]);
    assert!(
        out.status.success(),
        "index failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn status_blocks_error_severity_rule_violation() {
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
    write_ticket(
        &repo,
        "task-1",
        "todo",
        "aaaaaaaa-0000-0000-0000-000000000001",
        None,
    );
    index_repo(&repo);

    let out = ticketry(&repo, &["status", "task-1", "done"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(
        !out.status.success(),
        "expected non-zero exit, stderr={stderr}"
    );
    assert!(stderr.contains("error[ASSIGNEE_REQUIRED]"));
    assert!(stderr.contains("assignee must be set before marking done"));
    assert!(stderr.contains("Workflow rule violation(s) blocked the status change"));

    let current = ticketry(&repo, &["status", "task-1", "--plain"]);
    assert_eq!(
        String::from_utf8_lossy(&current.stdout).trim(),
        "todo",
        "status must remain unchanged after blocked transition"
    );
}

#[test]
fn status_allows_warning_severity_rule_violation() {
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
    write_ticket(
        &repo,
        "task-1",
        "todo",
        "aaaaaaaa-0000-0000-0000-000000000001",
        None,
    );
    index_repo(&repo);

    let out = ticketry(&repo, &["status", "task-1", "done"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);

    assert!(
        out.status.success(),
        "warning should not block, stderr={stderr}"
    );
    assert!(stderr.contains("warning[ASSIGNEE_RECOMMENDED]"));
    assert!(stderr.contains("assignee should be set before marking done"));
    assert!(stdout.contains("task-1: 'todo' → 'done'"));

    let current = ticketry(&repo, &["status", "task-1", "--plain"]);
    assert_eq!(String::from_utf8_lossy(&current.stdout).trim(), "done");
}
