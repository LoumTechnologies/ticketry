/// MCP server for ticketry — speaks JSON-RPC 2.0 over stdin/stdout.
///
/// Tools exposed:
///   list_tickets (mode=next|blocked), list_milestones, create_milestone,
///   index, board
mod dispatch;
mod rpc;
mod tools;

use anyhow::Result;
use serde_json::Value;
use std::io::{BufRead, Write};

use crate::rpc::{dispatch, Request, Response, Server};

fn main() -> Result<()> {
    ticketry_core::log::init(false);

    let server = Server::open()?;
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());

    for line in stdin.lock().lines() {
        let line = line?;
        if line.is_empty() {
            continue;
        }

        let response = match serde_json::from_str::<Request>(&line) {
            Err(e) => Response::err(Value::Null, -32700, format!("Parse error: {e}")),
            Ok(req) => {
                let id = req.id.unwrap_or(Value::Null);
                let params = req.params.unwrap_or(Value::Null);
                match dispatch(&server, &req.method, &params) {
                    Ok(result) => Response::ok(id, result),
                    Err(e) => Response::err(id, -32603, e.to_string()),
                }
            }
        };

        let json = serde_json::to_string(&response)?;
        writeln!(out, "{json}")?;
        out.flush()?;
    }

    Ok(())
}
