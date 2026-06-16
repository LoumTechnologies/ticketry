/// Integration tests for auto-derive behaviors driven by workflow automations.
use std::fs;
use std::path::Path;
use std::process::Command;

use ticketry_core::config::DEFAULT_AUTOMATIONS_TOML;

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

fn write_config(repo: &Path, automations: &str) {
    let content = format!(
        r#"[statuses]
list = ["todo", "done"]
default = "todo"

[ticket]
id_prefix = "task"
milestone_prefix = "milestone"
default_location = "work"

{automations}
"#
    );
    fs::write(repo.join(".ticketry.toml"), content).unwrap();
}

fn write_ticket(
    repo: &Path,
    slug: &str,
    id: &str,
    status: &str,
    parent_id: Option<&str>,
    relations_contains: Option<&[&str]>,
) {
    let work = repo.join("work");
    fs::create_dir_all(&work).unwrap();

    let mut yaml = format!(
        "---\nid: {id}\nslug: {slug}\nstatus: {status}\ntitle: {slug}\n\
         created_at: '2026-06-12T00:00:00Z'\nupdated_at: '2026-06-12T00:00:00Z'\n"
    );
    if let Some(pid) = parent_id {
        yaml.push_str(&format!("parent_id: {pid}\n"));
    }
    if let Some(ids) = relations_contains {
        yaml.push_str("relations:\n  contains:\n");
        for ms_id in ids {
            yaml.push_str(&format!("    - {ms_id}\n"));
        }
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
    let out = ticketry(repo, &["index"]);
    assert!(
        out.status.success(),
        "index failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn parent_auto_closes_when_all_children_done() {
    let (_dir, repo) = temp_repo();
    write_config(&repo, DEFAULT_AUTOMATIONS_TOML);

    let parent_id = "11111111-1111-1111-1111-111111111111";
    let child1_id = "22222222-2222-2222-2222-222222222222";
    let child2_id = "33333333-3333-3333-3333-333333333333";

    write_ticket(&repo, "task-1", parent_id, "todo", None, None);
    write_ticket(&repo, "task-1.1", child1_id, "done", Some(parent_id), None);
    write_ticket(&repo, "task-1.2", child2_id, "todo", Some(parent_id), None);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "task-1: seed parent and children"]);
    index_repo(&repo);

    let first = ticketry(&repo, &["status", "task-1.2", "done"]);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let stdout = String::from_utf8_lossy(&first.stdout);
    assert!(
        stdout.contains("↳ task-1: done (auto: auto-close-parent)"),
        "expected parent auto-close message, got: {stdout}"
    );

    let parent_status = ticketry(&repo, &["status", "task-1", "--plain"]);
    assert_eq!(
        String::from_utf8_lossy(&parent_status.stdout).trim(),
        "done"
    );
}

#[test]
fn parent_does_not_close_until_all_children_done() {
    let (_dir, repo) = temp_repo();
    write_config(&repo, DEFAULT_AUTOMATIONS_TOML);

    let parent_id = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
    let child1_id = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
    let child2_id = "cccccccc-cccc-cccc-cccc-cccccccccccc";

    write_ticket(&repo, "task-2", parent_id, "todo", None, None);
    write_ticket(&repo, "task-2.1", child1_id, "todo", Some(parent_id), None);
    write_ticket(&repo, "task-2.2", child2_id, "todo", Some(parent_id), None);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "task-2: seed"]);
    index_repo(&repo);

    let out = ticketry(&repo, &["status", "task-2.1", "done"]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("auto-close-parent"),
        "parent must not close after first child: {stdout}"
    );

    let parent_status = ticketry(&repo, &["status", "task-2", "--plain"]);
    assert_eq!(
        String::from_utf8_lossy(&parent_status.stdout).trim(),
        "todo"
    );
}

#[test]
fn milestone_auto_closes_when_all_contained_tickets_done() {
    let (_dir, repo) = temp_repo();
    write_config(&repo, DEFAULT_AUTOMATIONS_TOML);

    let ms_id = "dddddddd-dddd-dddd-dddd-dddddddddddd";
    let task1_id = "eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee";
    let task2_id = "ffffffff-ffff-ffff-ffff-ffffffffffff";

    write_ticket(&repo, "milestone-1", ms_id, "todo", None, None);
    // Mark milestone file as milestone type via is_milestone frontmatter.
    let ms_path = repo.join("work/milestone-1.task.md");
    let mut ms_content = fs::read_to_string(&ms_path).unwrap();
    ms_content = ms_content.replace(
        "title: milestone-1",
        "title: milestone-1\nis_milestone: true",
    );
    fs::write(&ms_path, ms_content).unwrap();

    write_ticket(&repo, "task-3", task1_id, "done", None, Some(&[ms_id]));
    write_ticket(&repo, "task-4", task2_id, "todo", None, Some(&[ms_id]));
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "milestone-1: seed"]);
    index_repo(&repo);

    let out = ticketry(&repo, &["status", "task-4", "done"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("↳ milestone-1: done (auto: auto-close-milestone)"),
        "expected milestone auto-close message, got: {stdout}"
    );

    let ms_status = ticketry(&repo, &["status", "milestone-1", "--plain"]);
    assert_eq!(String::from_utf8_lossy(&ms_status.stdout).trim(), "done");
}

#[test]
fn automation_chain_task_done_closes_parent_then_milestone() {
    let (_dir, repo) = temp_repo();
    write_config(&repo, DEFAULT_AUTOMATIONS_TOML);

    let ms_id = "11111111-1111-1111-1111-111111111111";
    let parent_id = "22222222-2222-2222-2222-222222222222";
    let child1_id = "33333333-3333-3333-3333-333333333333";
    let child2_id = "44444444-4444-4444-4444-444444444444";

    write_ticket(&repo, "milestone-1", ms_id, "todo", None, None);
    let ms_path = repo.join("work/milestone-1.task.md");
    let mut ms_content = fs::read_to_string(&ms_path).unwrap();
    ms_content = ms_content.replace(
        "title: milestone-1",
        "title: milestone-1\nis_milestone: true",
    );
    fs::write(&ms_path, ms_content).unwrap();

    write_ticket(&repo, "task-6", parent_id, "todo", None, None);
    write_ticket(
        &repo,
        "task-6.1",
        child1_id,
        "done",
        Some(parent_id),
        Some(&[ms_id]),
    );
    write_ticket(
        &repo,
        "task-6.2",
        child2_id,
        "todo",
        Some(parent_id),
        Some(&[ms_id]),
    );
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "task-6: seed chain"]);
    index_repo(&repo);

    let out = ticketry(&repo, &["status", "task-6.2", "done"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("↳ task-6: done (auto: auto-close-parent)"),
        "expected parent auto-close, got: {stdout}"
    );
    assert!(
        stdout.contains("↳ milestone-1: done (auto: auto-close-milestone)"),
        "expected milestone auto-close after final child done, got: {stdout}"
    );

    let parent_status = ticketry(&repo, &["status", "task-6", "--plain"]);
    assert_eq!(
        String::from_utf8_lossy(&parent_status.stdout).trim(),
        "done"
    );
    let ms_status = ticketry(&repo, &["status", "milestone-1", "--plain"]);
    assert_eq!(String::from_utf8_lossy(&ms_status.stdout).trim(), "done");
}

#[test]
fn disabled_parent_automation_prevents_auto_close() {
    let (_dir, repo) = temp_repo();
    let automations = r#"
[[workflow.automations]]
code = "auto-close-parent"
enabled = false
when = { status_becomes = "done" }
then = { on = "parent", set_status = "done" }
"#;
    write_config(&repo, automations);

    let parent_id = "10101010-1010-1010-1010-101010101010";
    let child_id = "20202020-2020-2020-2020-202020202020";

    write_ticket(&repo, "task-5", parent_id, "todo", None, None);
    write_ticket(&repo, "task-5.1", child_id, "todo", Some(parent_id), None);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "task-5: seed"]);
    index_repo(&repo);

    let out = ticketry(&repo, &["status", "task-5.1", "done"]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("auto-close-parent"),
        "disabled automation fired: {stdout}"
    );

    let parent_status = ticketry(&repo, &["status", "task-5", "--plain"]);
    assert_eq!(
        String::from_utf8_lossy(&parent_status.stdout).trim(),
        "todo"
    );
}
