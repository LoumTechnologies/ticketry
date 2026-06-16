use anyhow::{bail, Result};
use chrono::Utc;
use clap::{Args, Subcommand};
use std::path::{Path, PathBuf};
use ticketry_core::{parser, Config, Ticket, TicketFilter};

pub const DECISION_TYPE: &str = "decision";
pub const DECISION_EXTENSION: &str = ".decision.md";

/// Default ADR body scaffold (Nygard-style sections).
pub const ADR_TEMPLATE: &str = "\
## Context

What is the issue motivating this decision?

## Decision

What is the change we are proposing and/or doing?

## Consequences

What becomes easier or more difficult because of this change?
";

#[derive(Args)]
pub struct DecisionArgs {
    #[command(subcommand)]
    pub subcommand: DecisionCmd,
}

#[derive(Subcommand)]
pub enum DecisionCmd {
    /// Create a new architectural decision record
    New(DecisionNewArgs),
    /// List all decision entities
    List,
    /// Show a decision entity
    Show(DecisionShowArgs),
    /// Update a decision entity's title or body
    Update(DecisionUpdateArgs),
}

#[derive(Args)]
pub struct DecisionNewArgs {
    pub title: String,
    #[arg(short, long)]
    pub status: Option<String>,
    #[arg(long)]
    pub path: Option<PathBuf>,
    #[arg(short, long)]
    pub edit: bool,
    /// Create an empty body instead of the default ADR template
    #[arg(long)]
    pub no_template: bool,
}

#[derive(Args)]
pub struct DecisionShowArgs {
    pub id: String,
    #[arg(long)]
    pub plain: bool,
}

#[derive(Args)]
pub struct DecisionUpdateArgs {
    pub id: String,
    #[arg(short, long)]
    pub title: Option<String>,
    #[arg(short, long)]
    pub body: Option<String>,
    #[arg(short, long)]
    pub edit: bool,
}

pub fn run(args: DecisionArgs) -> Result<()> {
    match args.subcommand {
        DecisionCmd::New(a) => cmd_new(a),
        DecisionCmd::List => cmd_list(),
        DecisionCmd::Show(a) => cmd_show(a),
        DecisionCmd::Update(a) => cmd_update(a),
    }
}

fn cmd_new(args: DecisionNewArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;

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

    let slug = config.next_slug(
        &db,
        &branch,
        false,
        Some(&config.ticket.decision_prefix),
    )?;
    let file_path = resolve_decision_path(&args.path, &repo_root, &config, &slug)?;

    if let Some(parent) = file_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if file_path.exists() {
        bail!("File already exists: {}", file_path.display());
    }

    let body = if args.no_template {
        None
    } else {
        Some(ADR_TEMPLATE)
    };
    let content = parser::new_ticket_content(
        &slug,
        &status,
        None,
        false,
        &args.title,
        &[],
        &[],
        &[],
        Some(DECISION_TYPE),
        body,
    )?;
    std::fs::write(&file_path, &content)?;

    if args.edit {
        super::new::open_in_editor(&file_path)?;
    }

    let ticket = parser::parse_ticket_file(&file_path, &branch)?;
    db.upsert_ticket(&ticket)?;

    println!(
        "Created decision {} ({}) — {}",
        slug,
        ticket.id,
        file_path.display()
    );
    Ok(())
}

fn cmd_list() -> Result<()> {
    let (_, _, db, branch) = super::open_db()?;
    let decisions = db.query_tickets(&TicketFilter {
        branch: Some(branch),
        ticket_type: Some(DECISION_TYPE.to_string()),
        ..Default::default()
    })?;

    if decisions.is_empty() {
        println!("No decisions.");
        return Ok(());
    }

    for decision in &decisions {
        println!(
            "  ◆ {:20} [{}] {}",
            decision.slug, decision.status, decision.title
        );
    }
    Ok(())
}

fn cmd_show(args: DecisionShowArgs) -> Result<()> {
    let (repo_root, _, db, branch) = super::open_db()?;
    let decision = resolve_decision(&db, &repo_root, &args.id, &branch)?;

    if args.plain {
        println!("id: {}", decision.id);
        println!("slug: {}", decision.slug);
        println!("title: {}", decision.title);
        println!("type: decision");
        println!("status: {}", decision.status);
        println!("branch: {branch}");
        println!(
            "created_at: {}",
            decision.created_at.format("%Y-%m-%dT%H:%M:%SZ")
        );
        println!(
            "updated_at: {}",
            decision.updated_at.format("%Y-%m-%dT%H:%M:%SZ")
        );
        println!("file: {}", decision.path.display());
        if !decision.description.is_empty() {
            println!("body:");
            for line in decision.description.lines() {
                println!("  {line}");
            }
        }
        return Ok(());
    }

    let sep = "─".repeat(60);
    println!("{sep}");
    println!("  ◆ DECISION {}", decision.slug);
    println!("{sep}");
    println!("  {:14} {}", "Title:", decision.title);
    println!("  {:14} {}", "Status:", decision.status);
    println!("  {:14} {}", "UUID:", decision.id);
    println!(
        "  {:14} {}",
        "Created:",
        decision.created_at.format("%Y-%m-%d %H:%M UTC")
    );
    println!(
        "  {:14} {}",
        "Updated:",
        decision.updated_at.format("%Y-%m-%d %H:%M UTC")
    );
    println!("  {:14} {}", "File:", decision.path.display());
    if !decision.description.is_empty() {
        println!("{sep}");
        println!("{}", decision.description);
    }
    println!("{sep}");
    Ok(())
}

fn cmd_update(args: DecisionUpdateArgs) -> Result<()> {
    if args.title.is_none() && args.body.is_none() && !args.edit {
        bail!("Provide --title, --body, and/or --edit to update a decision");
    }

    let (repo_root, _, db, branch) = super::open_db()?;
    let decision = resolve_decision(&db, &repo_root, &args.id, &branch)?;
    let path = decision.path.clone();

    if args.edit {
        super::new::open_in_editor(&path)?;
        let updated = parser::parse_ticket_file(&path, &branch)?;
        ensure_decision_type(&updated)?;
        db.upsert_ticket(&updated)?;
        println!("Updated {}", updated.slug);
        return Ok(());
    }

    let mut ticket = parser::parse_ticket_file(&path, &branch)?;
    ensure_decision_type(&ticket)?;

    if let Some(title) = args.title {
        ticket.title = title;
    }
    if let Some(body_arg) = args.body {
        ticket.description = super::note::read_text_or_stdin(&body_arg)?;
    }
    ticket.updated_at = Utc::now();

    let content = parser::render_ticket(&ticket)?;
    std::fs::write(&path, content)?;

    let refreshed = parser::parse_ticket_file(&path, &branch)?;
    db.upsert_ticket(&refreshed)?;
    println!("Updated {}", refreshed.slug);
    Ok(())
}

pub fn resolve_decision_path(
    path_arg: &Option<PathBuf>,
    repo_root: &Path,
    config: &Config,
    slug: &str,
) -> Result<PathBuf> {
    let filename = format!("{slug}{DECISION_EXTENSION}");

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

fn resolve_decision(
    db: &ticketry_core::Database,
    repo_root: &Path,
    id_or_slug: &str,
    branch: &str,
) -> Result<Ticket> {
    let ticket = super::status::resolve_ticket(db, repo_root, id_or_slug, branch)?;
    ensure_decision_type(&ticket)?;
    Ok(ticket)
}

fn ensure_decision_type(ticket: &Ticket) -> Result<()> {
    if ticket.ticket_type.as_deref() == Some(DECISION_TYPE) {
        Ok(())
    } else {
        bail!("'{}' is not a decision entity", ticket.slug)
    }
}