//! task-123: integration tests for the built-in `decision` and `doc` ticket
//! types exposed via `ticketry new --type <t>`. These work without any
//! `[[ticket_types]]` config and apply default body templates that a
//! user-supplied `.ticketry/templates/<t>.md` can override.

use std::fs;
use std::process::Command;

use tempfile::TempDir;

/// Initialise a repo with NO `[[ticket_types]]` entries, exercising the
/// built-in-without-config path.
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
decision_prefix = "decision"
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

/// Read the body of the single ticket file created in `work/`.
fn read_only_work_file(dir: &TempDir) -> (String, String) {
    let work = dir.path().join("work");
    let entry = fs::read_dir(&work)
        .unwrap()
        .filter_map(|e| e.ok())
        .find(|e| e.path().extension().map(|x| x == "md").unwrap_or(false))
        .expect("a ticket file should exist in work/");
    let name = entry.file_name().to_string_lossy().into_owned();
    let content = fs::read_to_string(entry.path()).unwrap();
    (name, content)
}

#[test]
fn new_decision_without_config_applies_adr_template() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let out = ticketry(&dir, &["new", "--type", "decision", "Adopt event sourcing"]);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let (name, content) = read_only_work_file(&dir);
    assert!(
        name.starts_with("decision-1"),
        "slug should use decision prefix, got file {name}"
    );
    assert!(content.contains("## Context"), "body: {content}");
    assert!(content.contains("## Options"), "body: {content}");
    assert!(content.contains("## Decision"), "body: {content}");
    assert!(content.contains("## Consequences"), "body: {content}");
}

#[test]
fn new_doc_without_config_applies_doc_template() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let out = ticketry(&dir, &["new", "--type", "doc", "Architecture overview"]);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let (name, content) = read_only_work_file(&dir);
    assert!(
        name.starts_with("doc-1"),
        "slug should use doc prefix, got file {name}"
    );
    assert!(content.contains("## Overview"), "body: {content}");
}

#[test]
fn filesystem_template_overrides_builtin_decision() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let templates = dir.path().join(".ticketry/templates");
    fs::create_dir_all(&templates).unwrap();
    fs::write(
        templates.join("decision.md"),
        "## Custom Heading\n\nuser supplied content\n",
    )
    .unwrap();

    let out = ticketry(&dir, &["new", "--type", "decision", "Custom ADR"]);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let (_, content) = read_only_work_file(&dir);
    assert!(content.contains("## Custom Heading"), "body: {content}");
    assert!(content.contains("user supplied content"), "body: {content}");
    // Built-in ADR headings must NOT be present when overridden.
    assert!(!content.contains("## Consequences"), "body: {content}");
}

#[test]
fn explicit_body_suppresses_builtin_template() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let out = ticketry(
        &dir,
        &[
            "new",
            "--type",
            "decision",
            "Inline ADR",
            "--body",
            "just custom",
        ],
    );
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let (_, content) = read_only_work_file(&dir);
    assert!(content.contains("just custom"), "body: {content}");
    assert!(!content.contains("## Context"), "body: {content}");
}
