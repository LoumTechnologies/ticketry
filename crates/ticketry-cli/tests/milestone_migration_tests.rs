//! Integration tests for milestone format migration (task-95).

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

#[test]
fn fix_migrates_legacy_milestone_and_membership() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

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
    fs::write(
        dir.path().join("work/task-1.task.md"),
        "---\n\
id: 22222222-2222-2222-2222-222222222222\n\
slug: task-1\n\
status: todo\n\
title: Work item\n\
milestones:\n\
- 11111111-1111-1111-1111-111111111111\n\
created_at: '2024-01-01T00:00:00Z'\n\
updated_at: '2024-01-01T00:00:00Z'\n\
---\n",
    )
    .unwrap();

    ticketry(&dir, &["index", "--full"]);

    let fix = ticketry(&dir, &["fix"]);
    assert!(
        fix.status.success(),
        "fix failed: {}",
        String::from_utf8_lossy(&fix.stderr)
    );
    let stdout = String::from_utf8_lossy(&fix.stdout);
    assert!(stdout.contains("MILESTONE_MIGRATION"));
    assert!(stdout.contains("Migrated 2 ticket file(s)"));

    let ms_path = dir.path().join("work/milestone-1.task.md");
    assert!(ms_path.exists());
    assert!(!dir.path().join("work/milestone-1.milestone.md").exists());
    let ms_content = fs::read_to_string(&ms_path).unwrap();
    assert!(ms_content.contains("ticket_type: milestone"));
    assert!(!ms_content.contains("is_milestone"));

    let task_content = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(task_content.contains("relations:"));
    assert!(task_content.contains("contains:"));
    assert!(!task_content.contains("milestones:"));

    let fix_again = ticketry(&dir, &["fix"]);
    assert!(fix_again.status.success());
    let stdout2 = String::from_utf8_lossy(&fix_again.stdout);
    assert!(stdout2.contains("No issues found"));

    ticketry(&dir, &["index", "--full"]);
    let list = ticketry(&dir, &["milestone", "list"]);
    assert!(list.status.success());
    let list_out = String::from_utf8_lossy(&list.stdout);
    assert!(list_out.contains("Release"));

    let show = ticketry(
        &dir,
        &["milestone", "show", "11111111-1111-1111-1111-111111111111"],
    );
    assert!(show.status.success());
    let show_out = String::from_utf8_lossy(&show.stdout);
    assert!(show_out.contains("Work item"));
}

#[test]
fn milestone_new_uses_migrated_format() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let out = ticketry(&dir, &["milestone", "new", "Sprint"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let work: Vec<_> = fs::read_dir(dir.path().join("work"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(work
        .iter()
        .any(|n| n.ends_with(".task.md") && n.starts_with("milestone-")));
    assert!(!work.iter().any(|n| n.ends_with(".milestone.md")));

    let path = work
        .iter()
        .find(|n| n.starts_with("milestone-") && n.ends_with(".task.md"))
        .map(|n| dir.path().join("work").join(n))
        .unwrap();
    let content = fs::read_to_string(path).unwrap();
    assert!(content.contains("ticket_type: milestone"));
}

/// task-127: `ticketry new -m <slug>` must link the ticket to the milestone in
/// the index (it appears in `milestone show`) and must NOT write the legacy
/// top-level `milestones:` list that trips the MILESTONE_MIGRATION health warning.
#[test]
fn new_with_milestone_links_via_relations_contains() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    // Create a milestone (slug auto-assigned, e.g. milestone-1).
    let ms = ticketry(&dir, &["milestone", "new", "Release"]);
    assert!(
        ms.status.success(),
        "milestone new failed: {}",
        String::from_utf8_lossy(&ms.stderr)
    );
    let ms_out = String::from_utf8_lossy(&ms.stdout);
    // "Created milestone milestone-1 (<uuid>) — <path>"
    let ms_slug = ms_out
        .split_whitespace()
        .nth(2)
        .expect("milestone slug in output")
        .to_string();
    let ms_uuid = ms_out
        .split('(')
        .nth(1)
        .and_then(|s| s.split(')').next())
        .expect("milestone uuid in output")
        .to_string();

    // Create a ticket attached to the milestone by slug.
    let new = ticketry(&dir, &["new", "Work item", "-m", &ms_slug]);
    assert!(
        new.status.success(),
        "new -m failed: {}",
        String::from_utf8_lossy(&new.stderr)
    );

    // The ticket file must use canonical relations.contains with the milestone
    // UUID, and must NOT contain a legacy top-level `milestones:` list.
    let task_path = dir.path().join("work/task-1.task.md");
    let task_content = fs::read_to_string(&task_path).unwrap();
    assert!(
        task_content.contains("relations:") && task_content.contains("contains:"),
        "expected relations.contains, got:\n{task_content}"
    );
    assert!(
        task_content.contains(&ms_uuid),
        "membership must reference the milestone UUID, got:\n{task_content}"
    );
    assert!(
        !task_content.contains("milestones:"),
        "must not write legacy top-level milestones list, got:\n{task_content}"
    );

    // Index and confirm the ticket appears under the milestone. Use the
    // milestone UUID here: resolving a milestone *slug* in `milestone show` is a
    // separate bug (task-128); this test covers only task-127 (membership is
    // written as canonical relations.contains and links in the index).
    ticketry(&dir, &["index", "--full"]);
    let show = ticketry(&dir, &["milestone", "show", &ms_uuid]);
    assert!(show.status.success());
    let show_out = String::from_utf8_lossy(&show.stdout);
    assert!(
        show_out.contains("Work item"),
        "milestone show should list the ticket, got:\n{show_out}"
    );
    assert!(!show_out.contains("(no tickets)"));

    // No MILESTONE_MIGRATION warning should fire.
    let fix = ticketry(&dir, &["fix"]);
    assert!(fix.status.success());
    let fix_out = String::from_utf8_lossy(&fix.stdout);
    assert!(
        !fix_out.contains("MILESTONE_MIGRATION"),
        "no migration warning expected, got:\n{fix_out}"
    );
}

/// Helper: create a milestone + a member ticket linked by slug, index, and
/// return the milestone (slug, uuid). Used by the task-128 slug-resolution tests.
fn milestone_with_member(dir: &TempDir) -> (String, String) {
    let ms = ticketry(dir, &["milestone", "new", "Release"]);
    assert!(ms.status.success());
    let ms_out = String::from_utf8_lossy(&ms.stdout);
    let ms_slug = ms_out.split_whitespace().nth(2).unwrap().to_string();
    let ms_uuid = ms_out
        .split('(')
        .nth(1)
        .and_then(|s| s.split(')').next())
        .unwrap()
        .to_string();
    let new = ticketry(dir, &["new", "Work item", "-m", &ms_slug]);
    assert!(new.status.success());
    ticketry(dir, &["index", "--full"]);
    (ms_slug, ms_uuid)
}

/// task-128: `milestone show <slug>` must resolve the slug and list members,
/// identical to the UUID form. Previously it exited non-zero with no output.
#[test]
fn milestone_show_resolves_slug() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    let (ms_slug, _) = milestone_with_member(&dir);

    let show = ticketry(&dir, &["milestone", "show", &ms_slug]);
    assert!(
        show.status.success(),
        "milestone show <slug> should succeed, stderr: {}",
        String::from_utf8_lossy(&show.stderr)
    );
    let out = String::from_utf8_lossy(&show.stdout);
    assert!(
        out.contains("Work item"),
        "milestone show <slug> should list the member, got:\n{out}"
    );
    assert!(!out.contains("(no tickets)"));
}

/// task-128: `list -m <slug>` must resolve the slug and list members.
#[test]
fn list_filters_by_milestone_slug() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    let (ms_slug, _) = milestone_with_member(&dir);

    let list = ticketry(&dir, &["list", "-m", &ms_slug]);
    assert!(
        list.status.success(),
        "list -m <slug> should succeed, stderr: {}",
        String::from_utf8_lossy(&list.stderr)
    );
    let out = String::from_utf8_lossy(&list.stdout);
    assert!(
        out.contains("Work item"),
        "list -m <slug> should list the member, got:\n{out}"
    );
}

/// task-128: an unresolvable milestone reference must fail loudly with a
/// non-empty error — never a silent non-zero exit, and never a silent-empty
/// listing of every ticket.
#[test]
fn unknown_milestone_ref_errors_loudly() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    milestone_with_member(&dir);

    let show = ticketry(&dir, &["milestone", "show", "milestone-999"]);
    assert!(
        !show.status.success(),
        "show of unknown milestone must fail"
    );
    assert!(
        !String::from_utf8_lossy(&show.stderr).trim().is_empty(),
        "unknown milestone show must print an error message"
    );

    let list = ticketry(&dir, &["list", "-m", "milestone-999"]);
    assert!(
        !list.status.success(),
        "list -m of unknown milestone must fail, not silently list everything"
    );
    assert!(
        !String::from_utf8_lossy(&list.stderr).trim().is_empty(),
        "unknown -m must print an error message"
    );
}
