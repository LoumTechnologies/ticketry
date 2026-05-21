use anyhow::{bail, Result};
use clap::Args;
use std::path::PathBuf;
use ticketry_core::parser;

#[derive(Args)]
pub struct NewArgs {
    /// Ticket title
    pub title: String,

    /// Initial status (defaults to config default)
    #[arg(short, long)]
    pub status: Option<String>,

    /// Parent ticket ID (creates a child ticket)
    #[arg(short, long)]
    pub parent: Option<String>,

    /// Milestone IDs to associate (comma-separated or repeated flag)
    #[arg(short, long, value_delimiter = ',')]
    pub milestone: Vec<String>,

    /// Ticket IDs this ticket depends on (comma-separated or repeated flag)
    #[arg(short, long, value_delimiter = ',')]
    pub depends_on: Vec<String>,

    /// Directory or file path where the ticket file should be created.
    /// Defaults to the `default_location` in .ticketry.toml.
    /// If a directory is given, the file is named `{id}.task.md` inside it.
    #[arg(long)]
    pub path: Option<PathBuf>,

    /// Open the new ticket in $EDITOR immediately
    #[arg(short, long)]
    pub edit: bool,
}

pub fn run(args: NewArgs) -> Result<()> {
    let (repo_root, mut config, db, branch) = super::open_db()?;

    let status = args
        .status
        .unwrap_or_else(|| config.statuses.default.clone());

    if !config.is_valid_status(&status) {
        bail!(
            "Invalid status '{}'. Valid statuses: {}",
            status,
            config.statuses.list.join(", ")
        );
    }

    let (id, parent_id) = match args.parent {
        Some(ref parent_id) => {
            if db.get_ticket(parent_id, &branch).is_err() {
                bail!("Parent ticket '{}' not found on branch '{}'", parent_id, branch);
            }
            let child_id = db.next_child_id(parent_id, &branch)?;
            (child_id, Some(parent_id.as_str()))
        }
        None => {
            let id = config.next_task_id();
            (id, None)
        }
    };

    if !args.depends_on.is_empty() {
        if let Some(cycle) = db.check_would_create_cycle(&branch, &id, &args.depends_on)? {
            bail!("Circular dependency detected: {}", cycle.join(" → "));
        }
    }

    let file_path = resolve_ticket_path(&args.path, &repo_root, &config, &id, false)?;

    if let Some(parent) = file_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    if file_path.exists() {
        bail!("File already exists: {}", file_path.display());
    }

    let content = parser::new_ticket_content(
        &id,
        &status,
        parent_id,
        false,
        &args.title,
        &args.milestone,
        &args.depends_on,
        &config.ticket.definition_of_done,
    );
    std::fs::write(&file_path, &content)?;

    // Bump counter only for top-level tickets (children use DB-derived IDs)
    if parent_id.is_none() {
        config.save(&repo_root)?;
    }

    let ticket = parser::parse_ticket_file(&file_path, &branch)?;
    db.upsert_ticket(&ticket)?;

    println!("Created {} — {}", id, file_path.display());

    if args.edit {
        open_in_editor(&file_path)?;
        let updated = parser::parse_ticket_file(&file_path, &branch)?;
        db.upsert_ticket(&updated)?;
    }

    Ok(())
}

/// Resolve the output file path for a ticket.
/// If `path_arg` is given and is a directory, the file is `{dir}/{id}.task.md`.
/// If `path_arg` is given and is a file path (has `.md` suffix), use it directly.
/// Otherwise use `{default_location}/{id}.task.md`.
pub fn resolve_ticket_path(
    path_arg: &Option<PathBuf>,
    repo_root: &std::path::Path,
    config: &ticketry_core::Config,
    id: &str,
    is_milestone: bool,
) -> Result<PathBuf> {
    let ext = if is_milestone { ".milestone.md" } else { ".task.md" };
    let filename = format!("{id}{ext}");

    if let Some(p) = path_arg {
        let resolved = if p.is_absolute() {
            p.clone()
        } else {
            std::env::current_dir()?.join(p)
        };
        if resolved.is_dir() {
            return Ok(resolved.join(&filename));
        }
        return Ok(resolved);
    }

    Ok(config.default_ticket_dir(repo_root).join(&filename))
}

pub fn open_in_editor(path: &std::path::Path) -> Result<()> {
    let editor = std::env::var("EDITOR")
        .or_else(|_| std::env::var("VISUAL"))
        .unwrap_or_else(|_| "vi".to_string());
    let status = std::process::Command::new(&editor).arg(path).status()?;
    if !status.success() {
        bail!("Editor '{}' exited with non-zero status", editor);
    }
    Ok(())
}
