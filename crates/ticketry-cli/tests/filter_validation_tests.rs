//! Integration tests for `-f key=value` validation (task-124).
//!
//! A `-f` filter against an unknown or relational key must fail loudly instead
//! of returning a silent-empty result.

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

/// Write a ticket file with an arbitrary `team` custom field and reindex.
fn seed_custom_field_ticket(dir: &TempDir, team: &str) {
    fs::write(
        dir.path().join("work/task-1.task.md"),
        format!(
            "---\n\
id: 11111111-1111-1111-1111-111111111111\n\
slug: task-1\n\
status: todo\n\
title: Build widget\n\
team: {team}\n\
created_at: '2024-01-01T00:00:00Z'\n\
updated_at: '2024-01-01T00:00:00Z'\n\
---\n\nbody\n"
        ),
    )
    .unwrap();
    ticketry(dir, &["index", "--full"]);
}

#[test]
fn filter_milestone_key_errors_with_m_hint() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    seed_custom_field_ticket(&dir, "core");

    let out = ticketry(&dir, &["list", "-f", "milestone=milestone-2"]);
    assert!(
        !out.status.success(),
        "expected non-zero exit, got: {:?}",
        out
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.is_empty(), "expected a message on stderr");
    assert!(
        stderr.contains("milestone"),
        "message should name the key: {stderr}"
    );
    assert!(
        stderr.contains("-m"),
        "message should suggest the -m flag: {stderr}"
    );
}

#[test]
fn filter_label_key_errors_with_l_hint() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    seed_custom_field_ticket(&dir, "core");

    let out = ticketry(&dir, &["list", "-f", "label=urgent"]);
    assert!(!out.status.success(), "expected non-zero exit: {:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("label") && stderr.contains("-l"),
        "message should name label and suggest -l: {stderr}"
    );
}

#[test]
fn filter_bogus_key_errors() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    seed_custom_field_ticket(&dir, "core");

    let out = ticketry(&dir, &["list", "-f", "nonsense=x"]);
    assert!(!out.status.success(), "expected non-zero exit: {:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("nonsense"),
        "message should name the unknown key: {stderr}"
    );
    assert!(
        stderr.contains("Unknown filter field"),
        "message should be actionable: {stderr}"
    );
    // The genuine custom field should be listed as a hint.
    assert!(
        stderr.contains("team"),
        "message should list known custom fields: {stderr}"
    );
}

#[test]
fn filter_real_custom_field_matches() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    seed_custom_field_ticket(&dir, "core");

    let out = ticketry(&dir, &["list", "-f", "team=core"]);
    assert!(out.status.success(), "expected exit 0: {:?}", out);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("task-1"),
        "matching ticket should be listed: {stdout}"
    );
}

#[test]
fn filter_real_custom_field_no_match_is_not_an_error() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    seed_custom_field_ticket(&dir, "core");

    let out = ticketry(&dir, &["list", "-f", "team=does-not-exist"]);
    assert!(
        out.status.success(),
        "valid key with empty result must exit 0: {:?}",
        out
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("No tickets found"),
        "empty result should print the normal message: {stdout}"
    );
}

#[test]
fn filter_core_column_still_works() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    seed_custom_field_ticket(&dir, "core");

    // `status` is a core column and has always been filterable via -f.
    let out = ticketry(&dir, &["list", "-f", "status=todo"]);
    assert!(out.status.success(), "expected exit 0: {:?}", out);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("task-1"),
        "status filter should match: {stdout}"
    );
}
