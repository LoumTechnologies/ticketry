/// Integration tests for `ticketry agents --check`.
use std::fs;
use std::path::Path;
use std::process::Command;

use ticketry_core::agents::{render_agents_section, upsert_section, SECTION_END, SECTION_START};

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

fn write_config(repo: &Path) {
    let content = r#"[statuses]
list = ["todo", "done"]
default = "todo"

[ticket]
id_prefix = "task"
milestone_prefix = "milestone"
default_location = "work"
"#;
    fs::write(repo.join(".ticketry.toml"), content).unwrap();
}

fn ticketry(repo: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ticketry"))
        .args(args)
        .current_dir(repo)
        .output()
        .expect("ticketry command")
}

#[test]
fn agents_check_warns_on_stale_section() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);

    let stale_body = "## Ticket Types\n\nstale content from yesterday\n";
    let content = upsert_section("# Agents\n\n", stale_body);
    fs::write(repo.join("AGENTS.md"), content).unwrap();

    let out = ticketry(&repo, &["agents", "--check"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(
        out.status.success(),
        "check must not block commits, stderr={stderr}"
    );
    assert!(stderr.contains("WARNING: AGENTS.md has a stale ticketry agents section."));
    assert!(stderr.contains("ticketry agents --output AGENTS.md"));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
}

#[test]
fn agents_check_is_silent_without_markers() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);
    fs::write(repo.join("AGENTS.md"), "# Custom doc without markers\n").unwrap();

    let out = ticketry(&repo, &["agents", "--check"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success());
    assert!(stderr.is_empty());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
}

#[test]
fn agents_check_is_silent_when_up_to_date() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);

    let config = ticketry_core::Config::load(&repo).unwrap();
    let current = render_agents_section(&config, Some(&repo));
    let content = upsert_section("# Agents\n\n", &current);
    fs::write(repo.join("AGENTS.md"), content).unwrap();

    let out = ticketry(&repo, &["agents", "--check"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success());
    assert!(stderr.is_empty());
}

#[test]
fn agents_check_checks_workflow_md_when_present() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);

    let config = ticketry_core::Config::load(&repo).unwrap();
    let current = render_agents_section(&config, Some(&repo));
    let fresh = upsert_section("# Agents\n\n", &current);
    fs::write(repo.join("AGENTS.md"), fresh).unwrap();

    let stale = upsert_section("# Workflow\n\n", "## Ticket Types\n\nold\n");
    fs::write(repo.join("WORKFLOW.md"), stale).unwrap();

    let out = ticketry(&repo, &["agents", "--check"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success());
    assert!(stderr.contains("WARNING: WORKFLOW.md has a stale ticketry agents section."));
    assert!(stderr.contains("ticketry agents --output WORKFLOW.md"));
}

#[test]
fn agents_output_preserves_surrounding_content() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);

    let before = "# My custom intro\n\nKeep this paragraph.\n\n";
    let after = "\n\n## Unrelated section\n\nStill here.\n";
    let stale = format!("{before}{SECTION_START}\n## Ticket Types\n\nold\n{SECTION_END}{after}");
    fs::write(repo.join("AGENTS.md"), stale).unwrap();

    let out = ticketry(&repo, &["agents", "--output", "AGENTS.md"]);
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    let updated = fs::read_to_string(repo.join("AGENTS.md")).unwrap();
    assert!(updated.starts_with(before.trim_end()));
    assert!(updated.contains("## Unrelated section"));
    assert!(updated.contains(SECTION_START));
    assert!(updated.contains(SECTION_END));
    assert!(!updated.contains("## Ticket Types\n\nold"));

    let check = ticketry(&repo, &["agents", "--check"]);
    assert!(check.status.success());
    assert!(String::from_utf8_lossy(&check.stderr).is_empty());
}
