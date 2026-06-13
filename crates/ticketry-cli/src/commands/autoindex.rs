use anyhow::Result;
use clap::{Args, Subcommand};
use std::fs;
use std::path::PathBuf;

#[derive(Args)]
pub struct AutoindexArgs {
    #[command(subcommand)]
    pub action: Option<AutoindexAction>,
}

#[derive(Subcommand)]
pub enum AutoindexAction {
    /// Turn on background indexing after git events (commit, merge, checkout)
    On,
    /// Turn off background indexing (hooks stay installed but become no-ops)
    Off,
    /// Show whether background indexing is enabled and hooks are installed
    Status,
}

/// The marker file whose presence enables the auto-index hooks. It lives
/// inside `.ticketry/`, which is gitignored, so the on/off state is never
/// committed — each clone decides for itself (re-running `ticketry init`).
const MARKER: &str = "autoindex-enabled";

/// Resolve `<main-repo-root>/.ticketry`, shared across all linked worktrees.
fn ticketry_dir() -> Result<PathBuf> {
    let cwd = std::env::current_dir()?;
    let repo_root = ticketry_core::git::find_repo_root(&cwd)
        .map_err(|_| anyhow::anyhow!("Not inside a git repository."))?;
    let main_root = ticketry_core::git::find_main_repo_root(&repo_root)?;
    Ok(main_root.join(".ticketry"))
}

pub fn is_enabled(ticketry_dir: &std::path::Path) -> bool {
    ticketry_dir.join(MARKER).exists()
}

pub fn enable(ticketry_dir: &std::path::Path) -> Result<()> {
    fs::create_dir_all(ticketry_dir)?;
    fs::write(ticketry_dir.join(MARKER), "")?;
    Ok(())
}

pub fn disable(ticketry_dir: &std::path::Path) -> Result<()> {
    let marker = ticketry_dir.join(MARKER);
    if marker.exists() {
        fs::remove_file(marker)?;
    }
    Ok(())
}

pub fn run(args: AutoindexArgs) -> Result<()> {
    let dir = ticketry_dir()?;

    match args.action.unwrap_or(AutoindexAction::Status) {
        AutoindexAction::On => {
            enable(&dir)?;
            println!("Auto-indexing enabled. Background reindex will run after git events.");
            if !hooks_installed(&dir) {
                println!("Note: auto-index git hooks are not installed yet — run `ticketry init`.");
            }
        }
        AutoindexAction::Off => {
            disable(&dir)?;
            println!("Auto-indexing disabled. Hooks remain installed but will not reindex.");
        }
        AutoindexAction::Status => {
            let enabled = is_enabled(&dir);
            println!(
                "Auto-indexing: {}",
                if enabled { "enabled" } else { "disabled" }
            );
            println!(
                "Git hooks:     {}",
                if hooks_installed(&dir) {
                    "installed"
                } else {
                    "not installed (run `ticketry init`)"
                }
            );
            if !enabled {
                println!("\nEnable with `ticketry autoindex on`.");
            }
        }
    }

    Ok(())
}

/// True if at least one of the auto-index hooks carries the ticketry section.
fn hooks_installed(ticketry_dir: &std::path::Path) -> bool {
    // ticketry_dir is `<main-root>/.ticketry`; the hooks live in the git dir.
    let Some(main_root) = ticketry_dir.parent() else {
        return false;
    };
    let hooks_dir = main_root.join(".git").join("hooks");
    crate::commands::init::AUTO_INDEX_HOOKS.iter().any(|name| {
        fs::read_to_string(hooks_dir.join(name))
            .map(|c| c.contains("### TICKETRY AUTO-INDEX ###"))
            .unwrap_or(false)
    })
}
