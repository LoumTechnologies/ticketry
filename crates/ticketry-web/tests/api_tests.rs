//! Integration tests for ticketry-web HTTP API.

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use ticketry_core::{parser, Config, Database};
use tower::ServiceExt;

fn temp_repo() -> (tempfile::TempDir, PathBuf) {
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
list = ["todo", "in-progress", "done"]
default = "todo"

[ticket]
id_prefix = "task"
milestone_prefix = "milestone"
default_location = "work"
"#;
    fs::write(repo.join(".ticketry.toml"), content).unwrap();
}

fn seed_ticket(repo: &Path, slug: &str, status: &str, title: &str) -> PathBuf {
    let path = repo
        .join("work")
        .join("todo")
        .join(format!("{slug}.task.md"));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let content =
        parser::new_ticket_content(slug, status, None, false, title, &[], &[], &[], None, None)
            .unwrap();
    fs::write(&path, content).unwrap();
    path
}

async fn body_json(body: Body) -> serde_json::Value {
    let bytes = body.collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn list_tickets_returns_indexed_tickets() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);
    let ticket_path = seed_ticket(&repo, "task-1", "todo", "Kanban test ticket");

    let config = Config::load(&repo).unwrap();
    let db_path = repo.join(".ticketry").join("index.db");
    let db = Database::open(&db_path).unwrap();
    let ticket = parser::parse_ticket_file(&ticket_path, "master").unwrap();
    db.upsert_ticket(&ticket).unwrap();

    let app = ticketry_web::test_router(repo.clone(), "master", db, config);

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/tickets")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let json = body_json(response.into_body()).await;
    let tickets = json.as_array().expect("array");
    assert_eq!(tickets.len(), 1);
    assert_eq!(tickets[0]["slug"], "task-1");
    assert_eq!(tickets[0]["status"], "todo");
    assert_eq!(tickets[0]["title"], "Kanban test ticket");
}

#[tokio::test]
async fn update_ticket_status_changes_status() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);
    let ticket_path = seed_ticket(&repo, "task-2", "todo", "Move me");

    let config = Config::load(&repo).unwrap();
    let db_path = repo.join(".ticketry").join("index.db");
    let db = Database::open(&db_path).unwrap();
    let ticket = parser::parse_ticket_file(&ticket_path, "master").unwrap();
    db.upsert_ticket(&ticket).unwrap();
    let id = ticket.id.clone();

    let app = ticketry_web::test_router(repo.clone(), "master", db, config);

    let response = app
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/tickets/{id}/status"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"status":"in-progress"}"#))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let json = body_json(response.into_body()).await;
    assert_eq!(json["status"], "in-progress");
    assert_eq!(json["slug"], "task-2");

    let file_content = fs::read_to_string(&ticket_path).unwrap();
    assert!(
        file_content.contains("status: in-progress"),
        "frontmatter not updated:\n{file_content}"
    );
}

#[tokio::test]
async fn update_ticket_status_rejects_invalid_status() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);
    let ticket_path = seed_ticket(&repo, "task-3", "todo", "Stay put");

    let config = Config::load(&repo).unwrap();
    let db_path = repo.join(".ticketry").join("index.db");
    let db = Database::open(&db_path).unwrap();
    let ticket = parser::parse_ticket_file(&ticket_path, "master").unwrap();
    db.upsert_ticket(&ticket).unwrap();
    let id = ticket.id.clone();

    let app = ticketry_web::test_router(repo.clone(), "master", db, config);

    let response = app
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/tickets/{id}/status"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"status":"bogus"}"#))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let json = body_json(response.into_body()).await;
    assert!(json["error"].as_str().unwrap().contains("Invalid status"));
}
