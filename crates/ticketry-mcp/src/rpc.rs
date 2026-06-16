use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use ticketry_core::{git, Config, Database};

use crate::dispatch::call_tool;
use crate::tools::tools_manifest;

#[derive(Deserialize)]
pub(crate) struct Request {
    pub(crate) id: Option<Value>,
    pub(crate) method: String,
    pub(crate) params: Option<Value>,
}

#[derive(Serialize)]
pub(crate) struct Response {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<RpcError>,
}

#[derive(Serialize)]
struct RpcError {
    code: i32,
    message: String,
}

impl Response {
    pub(crate) fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        }
    }
    pub(crate) fn err(id: Value, code: i32, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(RpcError {
                code,
                message: message.into(),
            }),
        }
    }
}

// ── Server state ─────────────────────────────────────────────────────────────

pub(crate) struct Server {
    pub(crate) repo_root: std::path::PathBuf,
    pub(crate) config: Config,
    pub(crate) db: Database,
}

impl Server {
    pub(crate) fn open() -> Result<Self> {
        let cwd = std::env::current_dir()?;
        let repo_root = git::find_repo_root(&cwd)?;
        let config = Config::load(&repo_root)?;
        let db = Database::open(&repo_root.join(".ticketry").join("index.db"))?;
        Ok(Self {
            repo_root,
            config,
            db,
        })
    }

    pub(crate) fn branch(&self) -> String {
        git::current_branch(&self.repo_root).unwrap_or_else(|_| "HEAD".into())
    }
}
pub(crate) fn dispatch(server: &Server, method: &str, params: &Value) -> Result<Value> {
    match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "ticketry", "version": env!("CARGO_PKG_VERSION") }
        })),

        "tools/list" => Ok(json!({ "tools": tools_manifest() })),

        "tools/call" => {
            let name = params["name"].as_str().unwrap_or("");
            let args = &params["arguments"];
            match call_tool(server, name, args) {
                Ok(value) => Ok(json!({
                    "content": [{ "type": "text", "text": value.to_string() }]
                })),
                Err(e) => Ok(json!({
                    "content": [{ "type": "text", "text": e.to_string() }],
                    "isError": true
                })),
            }
        }

        _ => anyhow::bail!("Method not found: {method}"),
    }
}
