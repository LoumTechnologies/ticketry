//! Small helper binary for file-manager integrations (Nautilus, etc.).
//!
//! Reads a `.task.md` / `.milestone.md` path and prints column-oriented JSON
//! to stdout: status, assignee, priority, and labels.

use std::path::PathBuf;

use clap::Parser;
use ticketry_meta::read_meta;
use ticketry_meta_cli::column_output;

#[derive(Parser, Debug)]
#[command(
    name = "ticketry-meta-cli",
    about = "Print ticket column metadata (status, assignee, priority, labels) as JSON"
)]
struct Args {
    /// Path to a `.task.md` or `.milestone.md` file.
    path: PathBuf,
}

fn main() {
    if let Err(err) = run() {
        eprintln!("{err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let meta = read_meta(&args.path)?;
    let columns = column_output(&meta);
    println!("{}", serde_json::to_string(&columns)?);
    Ok(())
}
