//! Integration tests for `--json` machine-readable output on new/list/show (task-122).

use std::fs;
use std::process::Command;

use serde_json::Value;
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
fn new_json_emits_four_key_object() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let out = ticketry(&dir, &["new", "first ticket", "--json"]);
    assert!(out.status.success(), "new --json should succeed");
    let stdout = String::from_utf8(out.stdout).unwrap();

    let v: Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("new --json stdout is not valid JSON ({e}): {stdout:?}"));

    for key in ["id", "slug", "path", "full_path"] {
        let field = v
            .get(key)
            .unwrap_or_else(|| panic!("missing key '{key}' in {v}"));
        let s = field
            .as_str()
            .unwrap_or_else(|| panic!("key '{key}' is not a string: {field}"));
        assert!(!s.is_empty(), "key '{key}' is empty");
    }

    // path is repo-relative, full_path is absolute.
    let path = v["path"].as_str().unwrap();
    let full_path = v["full_path"].as_str().unwrap();
    assert!(
        !path.starts_with('/'),
        "path should be repo-relative: {path}"
    );
    assert!(
        full_path.starts_with('/'),
        "full_path should be absolute: {full_path}"
    );
}

#[test]
fn new_json_with_depends_on_is_pure_json() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    // Create the dependency first and capture its slug.
    let first = ticketry(&dir, &["new", "dependency", "--json"]);
    assert!(first.status.success());
    let first_v: Value =
        serde_json::from_str(String::from_utf8(first.stdout).unwrap().trim()).unwrap();
    let dep_slug = first_v["slug"].as_str().unwrap().to_string();

    // Now create a ticket depending on it; stdout must be pure JSON with no
    // stray non-JSON lines (regression for the depends_on log leak).
    let out = ticketry(&dir, &["new", "second", "-d", &dep_slug, "--json"]);
    assert!(out.status.success(), "new -d --json should succeed");
    let stdout = String::from_utf8(out.stdout).unwrap();

    // The entire stdout must parse as a single JSON object.
    let v: Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("new -d --json stdout is not pure JSON ({e}): {stdout:?}"));
    assert!(v.is_object(), "expected a JSON object, got {v}");
    assert!(v.get("slug").is_some());

    // Belt-and-suspenders: exactly one non-empty line on stdout.
    let non_empty: Vec<&str> = stdout.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(
        non_empty.len(),
        1,
        "expected exactly one JSON line on stdout, got: {non_empty:?}"
    );
}

#[test]
fn list_json_emits_array() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    ticketry(&dir, &["new", "alpha"]);
    ticketry(&dir, &["new", "beta"]);

    let out = ticketry(&dir, &["list", "--json"]);
    assert!(out.status.success(), "list --json should succeed");
    let stdout = String::from_utf8(out.stdout).unwrap();

    let v: Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("list --json stdout is not valid JSON ({e}): {stdout:?}"));
    let arr = v.as_array().expect("list --json should be an array");
    assert_eq!(arr.len(), 2, "expected two tickets in the array");
    for rec in arr {
        assert!(rec.get("slug").is_some());
        assert!(rec.get("path").is_some());
        assert!(rec.get("full_path").is_some());
    }
}

#[test]
fn show_json_emits_object_with_slug() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let created = ticketry(&dir, &["new", "showme", "--json"]);
    let created_v: Value =
        serde_json::from_str(String::from_utf8(created.stdout).unwrap().trim()).unwrap();
    let slug = created_v["slug"].as_str().unwrap().to_string();

    let out = ticketry(&dir, &["show", &slug, "--json"]);
    assert!(out.status.success(), "show --json should succeed");
    let stdout = String::from_utf8(out.stdout).unwrap();

    let v: Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("show --json stdout is not valid JSON ({e}): {stdout:?}"));
    assert!(v.is_object(), "show --json should be an object");
    assert_eq!(v["slug"].as_str(), Some(slug.as_str()));
    assert!(v.get("title").is_some());
    assert!(v.get("path").is_some());
    assert!(v.get("full_path").is_some());
}

#[test]
fn edit_json_emits_four_key_object() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let created = ticketry(&dir, &["new", "editable", "--json"]);
    assert!(created.status.success());
    let created_v: Value =
        serde_json::from_str(String::from_utf8(created.stdout).unwrap().trim()).unwrap();
    let slug = created_v["slug"].as_str().unwrap().to_string();

    let out = ticketry(
        &dir,
        &[
            "edit",
            &slug,
            "--title",
            "edited title",
            "--body",
            "edited body",
            "--json",
        ],
    );
    assert!(
        out.status.success(),
        "edit --json should succeed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();

    let v: Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("edit --json stdout is not valid JSON ({e}): {stdout:?}"));
    assert!(v.is_object(), "edit --json should be an object");

    let keys = v.as_object().unwrap();
    assert_eq!(
        keys.len(),
        4,
        "edit --json should match new --json's compact shape: {v}"
    );
    for key in ["id", "slug", "path", "full_path"] {
        let field = v
            .get(key)
            .unwrap_or_else(|| panic!("missing key '{key}' in {v}"));
        let s = field
            .as_str()
            .unwrap_or_else(|| panic!("key '{key}' is not a string: {field}"));
        assert!(!s.is_empty(), "key '{key}' is empty");
    }
    assert_eq!(v["slug"].as_str(), Some(slug.as_str()));
}

/// Regression test: `milestone new` used to reject `--json` even though
/// `new`/`list`/`show`/`edit` all accept it, forcing callers to scrape the
/// slug out of a prose line. It should emit the same four-key shape.
#[test]
fn milestone_new_json_emits_four_key_object() {
    let dir = TempDir::new().unwrap();
    init_repo(&dir);

    let out = ticketry(&dir, &["milestone", "new", "a milestone", "--json"]);
    assert!(
        out.status.success(),
        "milestone new --json should succeed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();

    let v: Value = serde_json::from_str(stdout.trim()).unwrap_or_else(|e| {
        panic!("milestone new --json stdout is not valid JSON ({e}): {stdout:?}")
    });

    for key in ["id", "slug", "path", "full_path"] {
        let field = v
            .get(key)
            .unwrap_or_else(|| panic!("missing key '{key}' in {v}"));
        let s = field
            .as_str()
            .unwrap_or_else(|| panic!("key '{key}' is not a string: {field}"));
        assert!(!s.is_empty(), "key '{key}' is empty");
    }

    // Belt-and-suspenders: exactly one non-empty line on stdout (no prose mixed in).
    let non_empty: Vec<&str> = stdout.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(
        non_empty.len(),
        1,
        "expected exactly one JSON line on stdout, got: {non_empty:?}"
    );
}
