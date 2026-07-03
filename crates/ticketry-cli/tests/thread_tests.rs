/// Integration tests for `ticketry thread show --plain`.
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
fn thread_show_plain_includes_repo_relative_and_absolute_paths() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);

    let out = ticketry(&repo, &["new", "Path test ticket"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    ticketry(&repo, &["index"]);

    let show = ticketry(&repo, &["thread", "--plain", "task-1", "show"]);
    assert!(
        show.status.success(),
        "{}",
        String::from_utf8_lossy(&show.stderr)
    );
    let stdout = String::from_utf8_lossy(&show.stdout);

    let expected_rel = "path: work/task-1.task.md";
    // Canonicalize: libgit2's `workdir()` resolves symlinks (e.g. macOS
    // /var -> /private/var), so the CLI's absolute path may differ from
    // `repo` by that prefix unless we resolve it the same way here.
    let canonical_repo = repo.canonicalize().expect("canonicalize repo path");
    let expected_abs = format!(
        "file: {}",
        canonical_repo.join("work/task-1.task.md").display()
    );

    assert!(
        stdout.lines().any(|line| line == expected_rel),
        "expected `{expected_rel}` in output:\n{stdout}"
    );
    assert!(
        stdout.lines().any(|line| line == expected_abs),
        "expected `{expected_abs}` in output:\n{stdout}"
    );

    let path_line = stdout
        .lines()
        .position(|line| line.starts_with("path: "))
        .expect("path line");
    let file_line = stdout
        .lines()
        .position(|line| line.starts_with("file: "))
        .expect("file line");
    assert!(
        path_line < file_line,
        "path: should appear before file: in plain output"
    );
}
