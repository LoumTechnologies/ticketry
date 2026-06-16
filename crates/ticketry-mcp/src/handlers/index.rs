use anyhow::Result;
use serde_json::{json, Value};
use ticketry_core::git;

use crate::args::EmptyArgs;
use crate::rpc::Server;

pub(crate) fn handle_index(server: &Server, args: &Value) -> Result<Value> {
    let _args = EmptyArgs::from_value(args)?;
    let branches = git::list_local_branches(&server.repo_root)?;
    let mut count = 0;
    for b in &branches {
        count += server.db.reindex_branch(&server.repo_root, b)?;
    }
    Ok(json!({ "indexed": count, "branches": branches.len() }))
}
