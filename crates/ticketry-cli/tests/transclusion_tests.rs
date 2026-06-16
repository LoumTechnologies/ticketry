/// Integration tests for markdown transclusion in `ticketry show`.
use std::fs;
use std::path::Path;
use std::process::Command;

fn temp_repo() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let repo = dir.path().join("repo");
    fs::create_dir(&repo).unwrap();

    git(&repo, &["init", "-q", "-b", "master"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.com"]);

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
fn show_expands_standalone_include_in_ticket_body() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);
    fs::create_dir_all(repo.join("work")).unwrap();
    fs::create_dir_all(repo.join("docs/shared")).unwrap();

    fs::write(
        repo.join("docs/shared/snippet.md"),
        "## Snippet\n\nShared acceptance text.\n",
    )
    .unwrap();

    let out = ticketry(&repo, &["new", "Parent ticket"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let ticket_path = repo.join("work/task-1.task.md");
    let mut content = fs::read_to_string(&ticket_path).unwrap();
    content.push_str("\n@docs/shared/snippet.md\n");
    fs::write(&ticket_path, content).unwrap();

    ticketry(&repo, &["index"]);

    let show = ticketry(&repo, &["show", "task-1", "--plain"]);
    assert!(
        show.status.success(),
        "{}",
        String::from_utf8_lossy(&show.stderr)
    );
    let stdout = String::from_utf8_lossy(&show.stdout);

    assert!(stdout.contains("Shared acceptance text."));
    assert!(!stdout.contains("@docs/shared/snippet.md"));
}

#[test]
fn show_expands_ticket_include_body_only() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);
    fs::create_dir_all(repo.join("work")).unwrap();

    let source = ticketry(&repo, &["new", "Source ticket"]);
    assert!(source.status.success());

    let source_path = repo.join("work/task-1.task.md");
    let mut source_content = fs::read_to_string(&source_path).unwrap();
    source_content.push_str("\nSource narrative.\n");
    fs::write(&source_path, source_content).unwrap();

    let wrapper = ticketry(&repo, &["new", "Wrapper ticket"]);
    assert!(wrapper.status.success());

    let wrapper_path = repo.join("work/task-2.task.md");
    let marker = "---\n\n";
    let mut wrapper_content = fs::read_to_string(&wrapper_path).unwrap();
    let idx = wrapper_content.find(marker).unwrap() + marker.len();
    wrapper_content.truncate(idx);
    wrapper_content.push_str("@work/task-1.task.md\n");
    fs::write(&wrapper_path, wrapper_content).unwrap();

    ticketry(&repo, &["index"]);

    let show = ticketry(&repo, &["show", "task-2", "--plain"]);
    assert!(
        show.status.success(),
        "{}",
        String::from_utf8_lossy(&show.stderr)
    );
    let stdout = String::from_utf8_lossy(&show.stdout);

    assert!(stdout.contains("Source narrative."));
    assert!(!stdout.contains("slug: task-1"));
    assert!(!stdout.contains("@work/task-1.task.md"));
}

#[test]
fn show_preserves_inline_at_mentions() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);
    fs::create_dir_all(repo.join("work")).unwrap();

    let out = ticketry(&repo, &["new", "Mentions"]);
    assert!(out.status.success());

    let ticket_path = repo.join("work/task-1.task.md");
    let mut content = fs::read_to_string(&ticket_path).unwrap();
    content.push_str("\n@Sonnet please review.\n");
    fs::write(&ticket_path, content).unwrap();

    ticketry(&repo, &["index"]);

    let show = ticketry(&repo, &["show", "task-1", "--plain"]);
    assert!(show.status.success());
    let stdout = String::from_utf8_lossy(&show.stdout);

    assert!(stdout.contains("@Sonnet please review."));
}
