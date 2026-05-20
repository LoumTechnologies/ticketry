use anyhow::{bail, Result};
use clap::Args;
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

    /// Open the new ticket in $EDITOR immediately
    #[arg(short, long)]
    pub edit: bool,
}

pub fn run(args: NewArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;
    let work_dir = repo_root.join("work");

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

    let id = match args.parent {
        Some(ref parent_id) => {
            // Validate parent exists
            if db.get_ticket(parent_id, &branch).is_err() {
                bail!("Parent ticket '{}' not found on branch '{}'", parent_id, branch);
            }
            parser::next_child_id(parent_id, &work_dir, &config)?
        }
        None => parser::next_top_level_id(&work_dir, &config)?,
    };

    if !args.depends_on.is_empty() {
        if let Some(cycle) = db.check_would_create_cycle(&branch, &id, &args.depends_on)? {
            bail!("Circular dependency detected: {}", cycle.join(" → "));
        }
    }

    let status_dir = work_dir.join(&status);
    std::fs::create_dir_all(&status_dir)?;
    let file_path = status_dir.join(format!("{id}.md"));

    if file_path.exists() {
        bail!("File already exists: {}", file_path.display());
    }

    let content = parser::new_ticket_content(&args.title, &args.milestone, &args.depends_on, &config.ticket.definition_of_done);
    std::fs::write(&file_path, &content)?;

    // Parse and index the new ticket
    let ticket = parser::parse_ticket_file(&file_path, &work_dir, &branch, &config)?;
    db.upsert_ticket(&ticket)?;

    println!("Created {} — {}", id, file_path.display());

    if args.edit {
        open_in_editor(&file_path)?;
        // Re-parse and re-index after editing
        let updated = parser::parse_ticket_file(&file_path, &work_dir, &branch, &config)?;
        db.upsert_ticket(&updated)?;
    }

    Ok(())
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
