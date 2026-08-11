//! `ticketry agents` — print or install a Markdown module describing configured
//! ticket types, workflow rules, and automations.

use anyhow::Result;
use clap::Args;
use std::path::PathBuf;
use ticketry_core::agents::{
    find_stale_agent_sections, install_module, module_rel_path, render_agents_section,
    upsert_section, CONFIG_MODULE_ID, DEFAULT_CHECK_FILES, INSTRUCTIONS_DIR, SECTION_START,
};

#[derive(Args)]
pub struct AgentsArgs {
    /// Write (or update) the Markdown module.
    ///
    /// Defaults to `.instructions/ticketry-config.md` when the flag is present
    /// without a path. Paths under `.instructions/` are rewritten as whole files
    /// and get an `@.instructions/<id>.md` include in AGENTS.md. Other paths
    /// still use legacy sentinel markers for backward compatibility.
    #[arg(
        long,
        value_name = "FILE",
        num_args = 0..=1,
        default_missing_value = ".instructions/ticketry-config.md",
        conflicts_with = "check"
    )]
    pub output: Option<PathBuf>,

    /// Check whether installed agent modules (and any legacy marker sections)
    /// match the current config. Warns on stderr when stale; always exits 0.
    #[arg(long, conflicts_with = "output")]
    pub check: bool,
}

pub fn run(args: AgentsArgs) -> Result<()> {
    let repo_root = ticketry_core::git::find_repo_root(&std::env::current_dir()?)?;
    let config = ticketry_core::Config::load(&repo_root)?;

    if args.check {
        let stale = find_stale_agent_sections(&repo_root, &config, DEFAULT_CHECK_FILES);
        for file in stale {
            let regen = if file
                .replace('\\', "/")
                .starts_with(&format!("{INSTRUCTIONS_DIR}/"))
            {
                format!("ticketry agents --output {file}")
            } else {
                // Legacy marker-based install — point users at the new module path.
                format!(
                    "ticketry agents --output {}",
                    module_rel_path(CONFIG_MODULE_ID)
                )
            };
            eprintln!(
                "WARNING: {file} has a stale ticketry agents section.\n\
                 Regenerate with: {regen}"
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
            let abs = if path.is_absolute() {
                path.clone()
            } else {
                repo_root.join(&path)
            };
            let rel = abs
                .strip_prefix(&repo_root)
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|_| path.clone());
            let rel_str = rel.to_string_lossy().replace('\\', "/");

            if is_standalone_module_path(&rel_str) {
                let id = module_id_from_rel(&rel_str).unwrap_or(CONFIG_MODULE_ID);
                let report = install_module(&repo_root, id, &section)?;
                eprintln!(
                    "Written to {}",
                    report
                        .path
                        .strip_prefix(&repo_root)
                        .unwrap_or(&report.path)
                        .display()
                );
            } else {
                // Legacy: upsert a marked section into a mixed root file.
                let existing = if abs.exists() {
                    std::fs::read_to_string(&abs)?
                } else {
                    String::new()
                };
                let updated = upsert_section(&existing, &section);
                if let Some(parent) = abs.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&abs, &updated)?;
                eprintln!("Written to {} (legacy marker section)", path.display());
                if updated.contains(SECTION_START) {
                    eprintln!(
                        "hint: prefer `ticketry agents --output {}` for a standalone module",
                        module_rel_path(CONFIG_MODULE_ID)
                    );
                }
            }
        }
    }

    Ok(())
}

fn is_standalone_module_path(rel_path: &str) -> bool {
    rel_path.starts_with(&format!("{INSTRUCTIONS_DIR}/")) && rel_path.ends_with(".md")
}

fn module_id_from_rel(rel_path: &str) -> Option<&str> {
    let name = rel_path.strip_prefix(&format!("{INSTRUCTIONS_DIR}/"))?;
    name.strip_suffix(".md")
}
