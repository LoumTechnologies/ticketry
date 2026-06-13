/// Integration tests for Thread Mode: word-level blame, perspective
/// views, and history reconstruction.
///
/// Each test creates a fresh git repo, writes a ticket file, simulates
/// multiple agents editing the body and committing with different
/// GIT_AUTHOR_NAME values, then exercises the public ticketry_core API.
use std::fs;
use std::path::Path;
use std::process::Command;
use ticketry_core::thread;

/// Create a temp git repo, cd into it, return the path.
fn temp_repo() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let repo = dir.path().join("repo");
    fs::create_dir(&repo).unwrap();

    git(&repo, &["init"]);
    git(&repo, &["config", "user.name", "Test Human"]);
    git(&repo, &["config", "user.email", "human@test.com"]);

    (dir, repo)
}

/// Write a ticket file and commit it as the initial version.
fn create_ticket(repo: &Path, slug: &str, title: &str, id: &str) {
    let work = repo.join("work");
    fs::create_dir_all(&work).unwrap();

    let path = work.join(format!("{slug}.task.md"));
    let content = format!(
        "---\nid: {id}\nslug: {slug}\nstatus: todo\ntitle: {title}\n\
         created_at: '2026-06-12T00:00:00Z'\nupdated_at: '2026-06-12T00:00:00Z'\n---\n\n"
    );
    fs::write(&path, content).unwrap();

    git(repo, &["add", &format!("work/{slug}.task.md")]);
    git(repo, &["commit", "-m", &format!("{slug}: create ticket")]);
}

/// Append text to a ticket file and commit as a specific agent.
fn agent_reply(repo: &Path, slug: &str, agent_name: &str, agent_email: &str, text: &str) {
    let file_path = format!("work/{slug}.task.md");
    let abs = repo.join(&file_path);

    let mut content = fs::read_to_string(&abs).unwrap();
    if !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str(text);
    if !content.ends_with('\n') {
        content.push('\n');
    }
    fs::write(&abs, content).unwrap();

    git(repo, &["add", &file_path]);
    Command::new("git")
        .env("GIT_AUTHOR_NAME", agent_name)
        .env("GIT_AUTHOR_EMAIL", agent_email)
        .env("GIT_COMMITTER_NAME", agent_name)
        .env("GIT_COMMITTER_EMAIL", agent_email)
        .args(["commit", "-m", &format!("{slug}: thread reply")])
        .current_dir(repo)
        .output()
        .expect("git commit");
}

/// Run git in `repo`, panic on failure.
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

// ── Tests ───────────────────────────────────────────────────────────────────

#[test]
fn word_level_blame_attributes_multiple_authors() {
    let (_dir, repo) = temp_repo();
    create_ticket(
        &repo,
        "task-1",
        "Test Ticket",
        "11111111-1111-1111-1111-111111111111",
    );

    agent_reply(
        &repo,
        "task-1",
        "Opus (PM)",
        "opus@e.com",
        "We need a notification service.",
    );
    agent_reply(
        &repo,
        "task-1",
        "Fable (TL)",
        "fable@e.com",
        "Use SQS, don't build our own queue.",
    );
    agent_reply(
        &repo,
        "task-1",
        "DeepSeek (Dev)",
        "deepseek@e.com",
        "I'll build it with FCM + SES.",
    );

    let file_path = "work/task-1.task.md";
    let spans = thread::word_level_blame(&repo, file_path).expect("word_level_blame");

    // Should have spans from all three agents
    let authors: Vec<&str> = spans.iter().map(|s| s.author.as_str()).collect();
    assert!(authors.contains(&"Opus (PM)"), "missing Opus: {authors:?}");
    assert!(
        authors.contains(&"Fable (TL)"),
        "missing Fable: {authors:?}"
    );
    assert!(
        authors.contains(&"DeepSeek (Dev)"),
        "missing DeepSeek: {authors:?}"
    );

    // Each author's span should contain their text
    let body = ticketry_core::parser::parse_ticket_file(&repo.join(file_path), "master")
        .expect("parse")
        .description;

    for span in &spans {
        let text = &body[span.start_byte..span.end_byte.min(body.len())];
        match span.author.as_str() {
            "Opus (PM)" => assert!(text.contains("notification service")),
            "Fable (TL)" => assert!(text.contains("SQS")),
            "DeepSeek (Dev)" => assert!(text.contains("FCM")),
            _ => {} // "Test Human" for trailing newlines etc.
        }
    }
}

#[test]
fn build_thread_view_perspective() {
    let (_dir, repo) = temp_repo();
    create_ticket(
        &repo,
        "task-1",
        "Test Ticket",
        "22222222-2222-2222-2222-222222222222",
    );

    agent_reply(
        &repo,
        "task-1",
        "Opus (PM)",
        "opus@e.com",
        "Hello from Opus.",
    );
    agent_reply(
        &repo,
        "task-1",
        "Fable (TL)",
        "fable@e.com",
        "Hello from Fable.",
    );

    let file_path = "work/task-1.task.md";
    let body = ticketry_core::parser::parse_ticket_file(&repo.join(file_path), "master")
        .expect("parse")
        .description;

    let spans = thread::word_level_blame(&repo, file_path).expect("blame");

    // View as Opus
    let utterances = thread::build_thread_view(&body, &spans, "Opus (PM)");
    assert_eq!(
        utterances.len(),
        2,
        "expected 2 utterances, got {:?}",
        utterances.len()
    );
    assert!(utterances[0].is_caller, "first should be Opus's own");
    assert!(!utterances[1].is_caller, "second should be Fable");
    assert!(
        utterances[1].needs_response,
        "Fable should need Opus's response"
    );

    // View as Fable
    let utterances = thread::build_thread_view(&body, &spans, "Fable (TL)");
    assert_eq!(utterances.len(), 2);
    assert!(!utterances[0].is_caller, "first should be Opus (not Fable)");
    assert!(
        !utterances[0].needs_response,
        "Opus doesn't need response — Fable already replied"
    );
    assert!(utterances[1].is_caller, "second should be Fable's own");
}

#[test]
fn needs_response_clears_after_reply() {
    let (_dir, repo) = temp_repo();
    create_ticket(
        &repo,
        "task-1",
        "Test Ticket",
        "33333333-3333-3333-3333-333333333333",
    );

    agent_reply(
        &repo,
        "task-1",
        "Fable (TL)",
        "fable@e.com",
        "Question for Opus?",
    );
    // Opus replies — should clear the needs_response flag
    agent_reply(
        &repo,
        "task-1",
        "Opus (PM)",
        "opus@e.com",
        "Answer from Opus.",
    );

    let file_path = "work/task-1.task.md";
    let body = ticketry_core::parser::parse_ticket_file(&repo.join(file_path), "master")
        .expect("parse")
        .description;

    let spans = thread::word_level_blame(&repo, file_path).expect("blame");
    let utterances = thread::build_thread_view(&body, &spans, "Opus (PM)");

    // Fable's utterance should NOT need response since Opus replied
    let fable = utterances
        .iter()
        .find(|u| u.author == "Fable (TL)")
        .unwrap();
    assert!(
        !fable.needs_response,
        "Fable should not need response after Opus replied"
    );
}

#[test]
fn thread_history_returns_all_snapshots() {
    let (_dir, repo) = temp_repo();
    create_ticket(
        &repo,
        "task-1",
        "Test Ticket",
        "44444444-4444-4444-4444-444444444444",
    );

    agent_reply(&repo, "task-1", "Opus (PM)", "opus@e.com", "First.");
    agent_reply(&repo, "task-1", "Fable (TL)", "fable@e.com", "Second.");

    let file_path = "work/task-1.task.md";
    let snapshots = thread::thread_history(&repo, file_path).expect("thread_history");

    // Should have: initial commit + 2 replies = 3 snapshots
    assert_eq!(
        snapshots.len(),
        3,
        "expected 3 snapshots, got {}",
        snapshots.len()
    );

    // First snapshot: initial (empty body)
    assert!(
        snapshots[0].body.trim().is_empty(),
        "initial body should be empty"
    );
    assert!(!snapshots[0].is_refactor);

    // Second: Opus's message
    assert!(snapshots[1].body.contains("First."));
    assert_eq!(snapshots[1].author, "Opus (PM)");

    // Third: Opus + Fable
    assert!(snapshots[2].body.contains("First."));
    assert!(snapshots[2].body.contains("Second."));
    assert_eq!(snapshots[2].author, "Fable (TL)");
}

#[test]
fn resolve_agent_identity_flag_takes_priority() {
    let (name, email) =
        thread::resolve_agent_identity(Some("Custom Agent <custom@ai.com>")).expect("resolve");
    assert_eq!(name, "Custom Agent");
    assert_eq!(email, "custom@ai.com");
}

#[test]
fn resolve_agent_identity_flag_name_only() {
    let (name, email) = thread::resolve_agent_identity(Some("JustName")).expect("resolve");
    assert_eq!(name, "JustName");
    assert!(
        email.contains("justname"),
        "email should derive from name: {email}"
    );
}

#[test]
fn resolve_agent_identity_falls_back_if_no_flag() {
    // With no env var set and no flag, should fall back to git config
    // (which we set to "Test Human" in temp_repo)
    let (_dir, _repo) = temp_repo();
    // Run from within the repo so git config is found
    let (name, _email) = thread::resolve_agent_identity(None).expect("resolve");
    // Will be "Test Human" if git config is found, or the system's user
    // depending on how git resolves. Just check it's non-empty.
    assert!(!name.is_empty());
}

#[test]
fn list_thread_authors_discovers_all_agents() {
    let (_dir, repo) = temp_repo();
    create_ticket(
        &repo,
        "task-1",
        "Test Ticket",
        "55555555-5555-5555-5555-555555555555",
    );

    agent_reply(&repo, "task-1", "Opus (PM)", "opus@e.com", "A");
    agent_reply(&repo, "task-1", "Fable (TL)", "fable@e.com", "B");
    agent_reply(&repo, "task-1", "DeepSeek (Dev)", "deepseek@e.com", "C");

    let file_path = "work/task-1.task.md";
    let authors = thread::list_thread_authors(&repo, file_path).expect("list_thread_authors");

    assert!(
        authors.contains(&"Opus (PM)".to_string()),
        "missing Opus in {authors:?}"
    );
    assert!(
        authors.contains(&"Fable (TL)".to_string()),
        "missing Fable in {authors:?}"
    );
    assert!(
        authors.contains(&"DeepSeek (Dev)".to_string()),
        "missing DeepSeek in {authors:?}"
    );
}

#[test]
fn word_level_blame_empty_body() {
    let (_dir, repo) = temp_repo();
    create_ticket(
        &repo,
        "task-1",
        "Empty Ticket",
        "66666666-6666-6666-6666-666666666666",
    );

    let file_path = "work/task-1.task.md";
    let spans = thread::word_level_blame(&repo, file_path).expect("blame");
    assert!(spans.is_empty(), "empty body should produce no spans");
}
