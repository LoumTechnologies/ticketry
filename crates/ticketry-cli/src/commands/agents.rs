//! `ticketry agents` — print a Markdown section describing configured ticket types.

use anyhow::Result;
use clap::Args;
use std::path::PathBuf;
use ticketry_core::agents::{render_agents_section, upsert_section};

#[derive(Args)]
pub struct AgentsArgs {
    /// Write (or update) the Markdown section in this file instead of printing
    /// to stdout. The section is delimited by stable sentinel comments so
    /// subsequent runs replace only the generated block.
    #[arg(long, value_name = "FILE")]
    pub output: Option<PathBuf>,
}

pub fn run(args: AgentsArgs) -> Result<()> {
    let repo_root = ticketry_core::git::find_repo_root(&std::env::current_dir()?)?;
    let config = ticketry_core::Config::load(&repo_root)?;

    let section = render_agents_section(&config, Some(&repo_root));

    match args.output {
        None => {
            print!("{section}");
        }
        Some(path) => {
            let existing = if path.exists() {
                std::fs::read_to_string(&path)?
            } else {
                String::new()
            };
            let updated = upsert_section(&existing, &section);
            std::fs::write(&path, &updated)?;
            eprintln!("Written to {}", path.display());
        }
    }

    Ok(())
}
