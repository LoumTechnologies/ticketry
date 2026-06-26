//! Integration tests for `ticketry plan apply` (task-126).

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

fn write_plan(dir: &TempDir, name: &str, content: &str) -> String {
    let path = dir.path().join(name);
    fs::write(&path, content).unwrap();
    path.to_string_lossy().to_string()
}

/// Count ticket files in work/ (`.task.md` / `.milestone.md`).
fn work_file_count(dir: &TempDir) -> usize {
    fs::read_dir(dir.path().join("work"))
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.ends_with(".task.md") || n.ends_with(".milestone.md")
        })
        .count()
}

const HAPPY_PLAN: &str = r#"
milestone: Agent-facing CLI surface
tickets:
  - alias: a
    title: Triage incoming
    body: |
      ## Context
      Hand-written body for a.
  - alias: b
    title: Build the thing
    depends_on: [a, c]
  - alias: c
    title: Cleanup after
    depends_on: [a]
"#;

#[test]
fn plan_apply_creates_milestone_tickets_and_edges() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let plan = write_plan(&dir, "plan.yaml", HAPPY_PLAN);
    let out = ticketry(&dir, &["plan", "apply", &plan]);
    assert!(
        out.status.success(),
        "plan apply failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 1 milestone + 3 tickets.
    assert_eq!(work_file_count(&dir), 4);

    // All three tickets exist with assigned slugs.
    for slug in ["task-1", "task-2", "task-3"] {
        let show = ticketry(&dir, &["show", slug, "--plain"]);
        assert!(out.status.success());
        assert!(
            show.status.success(),
            "expected {slug} to exist: {}",
            String::from_utf8_lossy(&show.stderr)
        );
    }

    // Milestone membership: milestone-1 contains all three tickets.
    let ms = ticketry(&dir, &["milestone", "show", "milestone-1"]);
    let ms_out = String::from_utf8_lossy(&ms.stdout);
    assert!(ms.status.success());
    assert!(ms_out.contains("Triage incoming"), "ms show: {ms_out}");
    assert!(ms_out.contains("Build the thing"), "ms show: {ms_out}");
    assert!(ms_out.contains("Cleanup after"), "ms show: {ms_out}");

    // Dependency edges via show --json. b depends_on [a, c] (forward ref to c).
    let b = ticketry(&dir, &["show", "task-2", "--json"]);
    let b_json: serde_json::Value =
        serde_json::from_slice(&b.stdout).expect("show --json should emit valid JSON");
    let b_deps = b_json["depends_on"]
        .as_array()
        .expect("depends_on array")
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect::<Vec<_>>();
    // Deps may be stored/normalized as slugs or UUIDs; resolve by checking the
    // referenced tickets' ids/slugs. b should depend on exactly a (task-1) and
    // c (task-3).
    assert_eq!(b_deps.len(), 2, "b should have two deps: {b_deps:?}");

    // Resolve a's and c's ids.
    let a_json: serde_json::Value =
        serde_json::from_slice(&ticketry(&dir, &["show", "task-1", "--json"]).stdout).unwrap();
    let c_json: serde_json::Value =
        serde_json::from_slice(&ticketry(&dir, &["show", "task-3", "--json"]).stdout).unwrap();
    let a_id = a_json["id"].as_str().unwrap();
    let c_id = c_json["id"].as_str().unwrap();
    let dep_matches_a = b_deps.iter().any(|d| d == "task-1" || d == a_id);
    let dep_matches_c = b_deps.iter().any(|d| d == "task-3" || d == c_id);
    assert!(dep_matches_a, "b should depend on a: {b_deps:?}");
    assert!(
        dep_matches_c,
        "b should depend on c (forward ref): {b_deps:?}"
    );
}

#[test]
fn plan_apply_json_maps_every_alias() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let plan = write_plan(&dir, "plan.yaml", HAPPY_PLAN);
    let out = ticketry(&dir, &["plan", "apply", "--json", &plan]);
    assert!(
        out.status.success(),
        "plan apply --json failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let map: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("--json should emit valid JSON");
    for alias in ["a", "b", "c"] {
        let entry = &map[alias];
        assert!(entry.is_object(), "missing alias {alias}: {map}");
        assert!(entry["id"].is_string(), "alias {alias} missing id");
        assert!(entry["slug"].is_string(), "alias {alias} missing slug");
        assert!(entry["path"].is_string(), "alias {alias} missing path");
        assert!(
            entry["full_path"].is_string(),
            "alias {alias} missing full_path"
        );
    }
    assert_eq!(map["a"]["slug"], "task-1");
}

#[test]
fn plan_apply_body_present_vs_template() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let plan = write_plan(&dir, "plan.yaml", HAPPY_PLAN);
    let out = ticketry(&dir, &["plan", "apply", &plan]);
    assert!(out.status.success());

    // Ticket a has an explicit body.
    let a_body = fs::read_to_string(dir.path().join("work/task-1.task.md")).unwrap();
    assert!(
        a_body.contains("Hand-written body for a."),
        "a should carry its explicit body: {a_body}"
    );

    // Ticket b has no body and no template configured → empty body.
    let b_body = fs::read_to_string(dir.path().join("work/task-2.task.md")).unwrap();
    let b_after_fm = b_body.splitn(3, "---\n").nth(2).unwrap_or("");
    assert!(
        b_after_fm.trim().is_empty(),
        "b body should be empty (no template): {b_after_fm:?}"
    );
}

#[test]
fn plan_apply_duplicate_alias_fails_atomically() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    let before = work_file_count(&dir);

    let plan = write_plan(
        &dir,
        "plan.yaml",
        r#"
milestone: M
tickets:
  - alias: x
    title: One
  - alias: x
    title: Two
"#,
    );
    let out = ticketry(&dir, &["plan", "apply", &plan]);
    assert!(!out.status.success(), "duplicate alias should fail");
    assert!(String::from_utf8_lossy(&out.stderr).contains("duplicate alias"));
    assert_eq!(work_file_count(&dir), before, "no files should be created");
}

#[test]
fn plan_apply_unknown_dep_alias_fails_atomically() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    let before = work_file_count(&dir);

    let plan = write_plan(
        &dir,
        "plan.yaml",
        r#"
milestone: M
tickets:
  - alias: x
    title: One
    depends_on: [nope]
"#,
    );
    let out = ticketry(&dir, &["plan", "apply", &plan]);
    assert!(!out.status.success(), "unknown dep alias should fail");
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown alias"));
    assert_eq!(work_file_count(&dir), before, "no files should be created");
}

#[test]
fn plan_apply_cycle_fails_atomically() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);
    let before = work_file_count(&dir);

    let plan = write_plan(
        &dir,
        "plan.yaml",
        r#"
milestone: M
tickets:
  - alias: a
    title: A
    depends_on: [b]
  - alias: b
    title: B
    depends_on: [a]
"#,
    );
    let out = ticketry(&dir, &["plan", "apply", &plan]);
    assert!(!out.status.success(), "cycle should fail");
    assert!(String::from_utf8_lossy(&out.stderr).contains("circular dependency"));
    assert_eq!(work_file_count(&dir), before, "no files should be created");
}
