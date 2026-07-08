//! Integration tests for the `--quiet` / `TICKETRY_QUIET` flag, which
//! suppresses the health-check warning footer printed after each command
//! without hiding real errors (which are returned as `Err` from the command
//! and printed by `main` regardless of this flag).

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

    // A legacy `.milestone.md` file trips the MILESTONE_MIGRATION health
    // warning on every subsequent command (see milestone_migration_tests.rs).
    fs::write(
        dir.path().join("work/milestone-1.milestone.md"),
        "---\n\
id: 11111111-1111-1111-1111-111111111111\n\
slug: milestone-1\n\
status: todo\n\
is_milestone: true\n\
title: Release\n\
created_at: '2024-01-01T00:00:00Z'\n\
updated_at: '2024-01-01T00:00:00Z'\n\
---\n",
    )
    .unwrap();

    Command::new("git")
        .args(["add", "."])
        .current_dir(dir.path())
        .output()
        .unwrap();
    Command::new("git")
        .args(["commit", "-m", "init"])
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .current_dir(dir.path())
        .output()
        .unwrap();
}

#[test]
fn health_warning_is_printed_by_default() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let bin = env!("CARGO_BIN_EXE_ticketry");
    let out = Command::new(bin)
        .args(["list"])
        .current_dir(dir.path())
        .output()
        .unwrap();

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("MILESTONE_MIGRATION"),
        "expected the default (non-quiet) run to warn about the legacy milestone file, got:\n{stderr}"
    );
}

#[test]
fn quiet_flag_suppresses_health_warning() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let bin = env!("CARGO_BIN_EXE_ticketry");
    let out = Command::new(bin)
        .args(["--quiet", "list"])
        .current_dir(dir.path())
        .output()
        .unwrap();

    assert!(out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("MILESTONE_MIGRATION"),
        "--quiet should suppress the health warning footer, got:\n{stderr}"
    );
}

#[test]
fn ticketry_quiet_env_var_suppresses_health_warning() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let bin = env!("CARGO_BIN_EXE_ticketry");
    let out = Command::new(bin)
        .args(["list"])
        .env("TICKETRY_QUIET", "1")
        .current_dir(dir.path())
        .output()
        .unwrap();

    assert!(out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("MILESTONE_MIGRATION"),
        "TICKETRY_QUIET=1 should suppress the health warning footer, got:\n{stderr}"
    );
}

/// The whole point of `--quiet` is that it only silences warnings, never real
/// errors — unlike `2>/dev/null`, which hides both indiscriminately.
#[test]
fn quiet_flag_does_not_suppress_real_errors() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let bin = env!("CARGO_BIN_EXE_ticketry");
    let out = Command::new(bin)
        .args(["--quiet", "show", "does-not-exist"])
        .current_dir(dir.path())
        .output()
        .unwrap();

    assert!(!out.status.success(), "unknown ticket should still fail");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.trim().is_empty(),
        "--quiet must not swallow the actual error message"
    );
}
