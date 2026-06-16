//! `ticketry agents` — print a Markdown section describing configured ticket types.

use anyhow::Result;
use clap::Args;
use std::path::PathBuf;
use ticketry_core::agents::{
    find_stale_agent_sections, render_agents_section, upsert_section, DEFAULT_CHECK_FILES,
};

#[derive(Args)]
pub struct AgentsArgs {
    /// Write (or update) the Markdown section in this file instead of printing
    /// to stdout. The section is delimited by stable sentinel comments so
    /// subsequent runs replace only the generated block.
    #[arg(long, value_name = "FILE", conflicts_with = "check")]
    pub output: Option<PathBuf>,

    /// Check whether delimited agent sections in AGENTS.md and WORKFLOW.md are
    /// up to date. Warns on stderr when stale; always exits 0 (warning only).
    #[arg(long, conflicts_with = "output")]
    pub check: bool,
}

pub fn run(args: AgentsArgs) -> Result<()> {
    let repo_root = ticketry_core::git::find_repo_root(&std::env::current_dir()?)?;
    let config = ticketry_core::Config::load(&repo_root)?;

    if args.check {
        let stale = find_stale_agent_sections(&repo_root, &config, DEFAULT_CHECK_FILES);
        for file in stale {
            eprintln!(
                "WARNING: {file} has a stale ticketry agents section.\n\
                 Regenerate with: ticketry agents --output {file}"
            );
        }
        return Ok(());
    }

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
