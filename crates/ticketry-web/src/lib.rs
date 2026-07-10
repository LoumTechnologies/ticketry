use anyhow::Result;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{Html, IntoResponse, Response},
    routing::{get, patch, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::{net::SocketAddr, path::PathBuf, sync::Mutex};
use ticketry_core::{git, parser, reindex_branch, Config, Database, Ticket, TicketFilter};

struct AppInner {
    db: Database,
    config: Config,
}

struct AppState {
    inner: Mutex<AppInner>,
    repo_root: PathBuf,
    branch: String,
}

type SharedState = Arc<AppState>;

// ── Request / response types ──────────────────────────────────────────────────

#[derive(Deserialize)]
struct CreateTicketRequest {
    title: String,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    parent_id: Option<String>,
    #[serde(default)]
    description: Option<String>,
}

#[derive(Deserialize)]
struct UpdateStatusRequest {
    status: String,
}

#[derive(Deserialize, Default)]
struct ListTicketsQuery {
    status: Option<String>,
    milestone: Option<String>,
    label: Option<String>,
    search: Option<String>,
}

#[derive(Serialize)]
struct ConfigResponse {
    statuses: Vec<String>,
    default_status: String,
    branch: String,
    repo_root: String,
}

// ── API error type ─────────────────────────────────────────────────────────────

struct ApiError(StatusCode, String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}

fn server_err(e: impl ToString) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}
fn not_found(msg: impl ToString) -> ApiError {
    ApiError(StatusCode::NOT_FOUND, msg.to_string())
}
fn bad_request(msg: impl ToString) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, msg.to_string())
}

// ── Handlers ──────────────────────────────────────────────────────────────────

async fn serve_index() -> Html<&'static str> {
    Html(include_str!("../frontend/index.html"))
}

async fn get_config(State(state): State<SharedState>) -> impl IntoResponse {
    let inner = state.inner.lock().unwrap();
    Json(ConfigResponse {
        statuses: inner.config.statuses.list.clone(),
        default_status: inner.config.statuses.default.clone(),
        branch: state.branch.clone(),
        repo_root: state.repo_root.display().to_string(),
    })
}

async fn list_tickets(
    State(state): State<SharedState>,
    Query(params): Query<ListTicketsQuery>,
) -> Result<Json<Vec<Ticket>>, ApiError> {
    let inner = state.inner.lock().unwrap();
    let filter = TicketFilter {
        branch: Some(state.branch.clone()),
        status: params.status,
        milestone_id: params.milestone,
        label: params.label,
        search_query: params.search,
        is_milestone: Some(false),
        ..Default::default()
    };
    inner
        .db
        .query_tickets(&filter)
        .map(Json)
        .map_err(server_err)
}

async fn get_ticket_handler(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<Json<Ticket>, ApiError> {
    let inner = state.inner.lock().unwrap();
    inner
        .db
        .get_ticket(&id, &state.branch)
        .map(Json)
        .map_err(|_| not_found(format!("Ticket {id} not found")))
}

async fn create_ticket(
    State(state): State<SharedState>,
    Json(body): Json<CreateTicketRequest>,
) -> Result<(StatusCode, Json<Ticket>), ApiError> {
    let (slug, parent_id, file_path, dod, status) = {
        let inner = state.inner.lock().unwrap();
        let status = body
            .status
            .clone()
            .unwrap_or_else(|| inner.config.statuses.default.clone());

        if !inner.config.is_valid_status(&status) {
            return Err(bad_request(format!("Invalid status '{status}'")));
        }

        let (slug, parent_id) = match body.parent_id.as_deref() {
            Some(pid) => {
                let child_slug = inner
                    .db
                    .next_child_id(pid, &state.branch)
                    .map_err(server_err)?;
                (child_slug, Some(pid.to_string()))
            }
            None => {
                let slug = inner
                    .config
                    .next_slug(&inner.db, &state.branch, false, None)
                    .map_err(server_err)?;
                (slug, None)
            }
        };

        let file_path = inner
            .config
            .default_ticket_dir(&state.repo_root)
            .join(format!("{slug}.task.md"));
        let dod = inner.config.ticket.definition_of_done.clone();
        (slug, parent_id, file_path, dod, status)
    };

    let mut content = parser::new_ticket_content(
        &slug,
        &status,
        parent_id.as_deref(),
        false,
        &body.title,
        &[],
        &[],
        &dod,
        None,
        None,
    )
    .map_err(server_err)?;
    if let Some(desc) = &body.description {
        let desc = desc.trim();
        if !desc.is_empty() {
            content.push('\n');
            content.push_str(desc);
        }
    }

    if let Some(dir) = file_path.parent() {
        std::fs::create_dir_all(dir).map_err(server_err)?;
    }
    std::fs::write(&file_path, &content).map_err(server_err)?;

    let ticket = parser::parse_ticket_file(&file_path, &state.branch).map_err(server_err)?;

    {
        let inner = state.inner.lock().unwrap();
        inner.db.upsert_ticket(&ticket).map_err(server_err)?;
    }

    Ok((StatusCode::CREATED, Json(ticket)))
}

async fn update_ticket_status(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(body): Json<UpdateStatusRequest>,
) -> Result<Json<Ticket>, ApiError> {
    let ticket_path = {
        let inner = state.inner.lock().unwrap();

        if !inner.config.is_valid_status(&body.status) {
            return Err(bad_request(format!("Invalid status '{}'", body.status)));
        }

        inner
            .db
            .get_ticket(&id, &state.branch)
            .map_err(|_| not_found(format!("Ticket {id} not found")))?
            .path
    };

    parser::set_status_in_frontmatter(&ticket_path, &body.status).map_err(server_err)?;
    let updated = parser::parse_ticket_file(&ticket_path, &state.branch).map_err(server_err)?;

    {
        let inner = state.inner.lock().unwrap();
        inner.db.upsert_ticket(&updated).map_err(server_err)?;
    }

    Ok(Json(updated))
}

async fn delete_ticket_handler(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let ticket_path = {
        let inner = state.inner.lock().unwrap();
        inner
            .db
            .get_ticket(&id, &state.branch)
            .map_err(|_| not_found(format!("Ticket {id} not found")))?
            .path
    };

    std::fs::remove_file(&ticket_path).map_err(server_err)?;

    {
        let inner = state.inner.lock().unwrap();
        inner
            .db
            .delete_ticket(&id, &state.branch)
            .map_err(server_err)?;
    }

    Ok(StatusCode::NO_CONTENT)
}

async fn list_milestones(State(state): State<SharedState>) -> Result<Json<Vec<Ticket>>, ApiError> {
    let inner = state.inner.lock().unwrap();
    let filter = TicketFilter {
        branch: Some(state.branch.clone()),
        is_milestone: Some(true),
        ..Default::default()
    };
    inner
        .db
        .query_tickets(&filter)
        .map(Json)
        .map_err(server_err)
}

async fn sync_handler(
    State(state): State<SharedState>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let inner = state.inner.lock().unwrap();
    let count = reindex_branch(&inner.db, &state.repo_root, &state.branch).map_err(server_err)?;
    Ok(Json(serde_json::json!({ "indexed": count })))
}

// ── Server entry point ────────────────────────────────────────────────────────

pub const PORT: u16 = 7890;

/// Get the port from TICKETRY_UI_PORT environment variable, or use default PORT.
fn get_port() -> u16 {
    std::env::var("TICKETRY_UI_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(PORT)
}

pub fn run() -> Result<()> {
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async {
        let port = get_port();
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        println!("Ticketry web UI → http://{addr}");
        println!("Press Ctrl+C to stop");
        let _ = open::that(format!("http://{addr}"));
        serve(addr).await
    })
}

/// Start the web server in a background thread. Returns immediately.
/// The server runs until the process exits.
/// If port binding fails, the error is logged to stderr.
pub fn start_background() {
    std::thread::spawn(|| {
        let rt = match tokio::runtime::Runtime::new() {
            Ok(rt) => rt,
            Err(e) => {
                eprintln!("Failed to create tokio runtime for web UI: {e}");
                return;
            }
        };
        let port = get_port();
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        if let Err(e) = rt.block_on(serve(addr)) {
            eprintln!("Web UI server error (port {port}): {e}");
        }
    });
}

fn build_router(state: SharedState) -> Router {
    Router::new()
        .route("/", get(serve_index))
        .route("/api/config", get(get_config))
        .route("/api/tickets", get(list_tickets).post(create_ticket))
        .route(
            "/api/tickets/:id",
            get(get_ticket_handler).delete(delete_ticket_handler),
        )
        .route("/api/tickets/:id/status", patch(update_ticket_status))
        .route("/api/milestones", get(list_milestones))
        .route("/api/sync", post(sync_handler))
        .with_state(state)
}

fn make_state(repo_root: PathBuf, branch: String, db: Database, config: Config) -> SharedState {
    Arc::new(AppState {
        inner: Mutex::new(AppInner { db, config }),
        repo_root,
        branch,
    })
}

async fn serve(addr: SocketAddr) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let repo_root = git::find_repo_root(&cwd)?;
    let main_root = git::find_main_repo_root(&repo_root)?;
    let config = Config::load(&repo_root)?;
    let db = Database::open(&main_root.join(".ticketry").join("index.db"))?;
    let branch = git::current_branch(&repo_root)?;
    let _ = reindex_branch(&db, &repo_root, &branch);

    let state = make_state(repo_root, branch, db, config);
    let app = build_router(state);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

/// Build the API router for integration tests.
#[doc(hidden)]
pub fn test_router(repo_root: PathBuf, branch: &str, db: Database, config: Config) -> Router {
    build_router(make_state(repo_root, branch.to_string(), db, config))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // Mutex to serialize env var tests and prevent race conditions.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn test_get_port_from_env_valid() {
        let _guard = TEST_LOCK.lock().unwrap();
        std::env::set_var("TICKETRY_UI_PORT", "9999");
        let result = get_port();
        std::env::remove_var("TICKETRY_UI_PORT");
        assert_eq!(result, 9999);
    }

    #[test]
    fn test_get_port_from_env_invalid() {
        let _guard = TEST_LOCK.lock().unwrap();
        std::env::set_var("TICKETRY_UI_PORT", "not_a_number");
        let result = get_port();
        std::env::remove_var("TICKETRY_UI_PORT");
        assert_eq!(result, PORT);
    }

    #[test]
    fn test_get_port_from_env_empty() {
        let _guard = TEST_LOCK.lock().unwrap();
        std::env::set_var("TICKETRY_UI_PORT", "");
        let result = get_port();
        std::env::remove_var("TICKETRY_UI_PORT");
        assert_eq!(result, PORT);
    }
}
