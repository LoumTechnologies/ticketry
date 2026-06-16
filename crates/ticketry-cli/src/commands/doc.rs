use anyhow::{bail, Result};
use chrono::Utc;
use clap::{Args, Subcommand};
use std::path::{Path, PathBuf};
use ticketry_core::{parser, Config, Ticket, TicketFilter};

pub const DOC_TYPE: &str = "doc";
pub const DOC_EXTENSION: &str = ".doc.md";

#[derive(Args)]
pub struct DocArgs {
    #[command(subcommand)]
    pub subcommand: DocCmd,
}

#[derive(Subcommand)]
pub enum DocCmd {
    /// Create a new documentation entity
    New(DocNewArgs),
    /// List all documentation entities
    List,
    /// Show a documentation entity
    Show(DocShowArgs),
    /// Update a documentation entity's title or body
    Update(DocUpdateArgs),
}

#[derive(Args)]
pub struct DocNewArgs {
    pub title: String,
    #[arg(short, long)]
    pub status: Option<String>,
    #[arg(long)]
    pub path: Option<PathBuf>,
    #[arg(short, long)]
    pub edit: bool,
}

#[derive(Args)]
pub struct DocShowArgs {
    pub id: String,
    #[arg(long)]
    pub plain: bool,
}

#[derive(Args)]
pub struct DocUpdateArgs {
    pub id: String,
    #[arg(short, long)]
    pub title: Option<String>,
    #[arg(short, long)]
    pub body: Option<String>,
    #[arg(short, long)]
    pub edit: bool,
}

pub fn run(args: DocArgs) -> Result<()> {
    match args.subcommand {
        DocCmd::New(a) => cmd_new(a),
        DocCmd::List => cmd_list(),
        DocCmd::Show(a) => cmd_show(a),
        DocCmd::Update(a) => cmd_update(a),
    }
}

fn cmd_new(args: DocNewArgs) -> Result<()> {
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

    let slug = config.next_slug(&db, &branch, false, Some(&config.ticket.doc_prefix))?;
    let file_path = resolve_doc_path(&args.path, &repo_root, &config, &slug)?;

    if let Some(parent) = file_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if file_path.exists() {
        bail!("File already exists: {}", file_path.display());
    }

    let content = parser::new_ticket_content(
        &slug,
        &status,
        None,
        false,
        &args.title,
        &[],
        &[],
        &[],
        Some(DOC_TYPE),
        None,
    )?;
    std::fs::write(&file_path, &content)?;

    if args.edit {
        super::new::open_in_editor(&file_path)?;
    }

    let ticket = parser::parse_ticket_file(&file_path, &branch)?;
    db.upsert_ticket(&ticket)?;

    println!(
        "Created doc {} ({}) — {}",
        slug,
        ticket.id,
        file_path.display()
    );
    Ok(())
}

fn cmd_list() -> Result<()> {
    let (_, _, db, branch) = super::open_db()?;
    let docs = db.query_tickets(&TicketFilter {
        branch: Some(branch),
        ticket_type: Some(DOC_TYPE.to_string()),
        ..Default::default()
    })?;

    if docs.is_empty() {
        println!("No docs.");
        return Ok(());
    }

    for doc in &docs {
        println!("  ◇ {:20} [{}] {}", doc.slug, doc.status, doc.title);
    }
    Ok(())
}

fn cmd_show(args: DocShowArgs) -> Result<()> {
    let (repo_root, _, db, branch) = super::open_db()?;
    let doc = resolve_doc(&db, &repo_root, &args.id, &branch)?;

    if args.plain {
        println!("id: {}", doc.id);
        println!("slug: {}", doc.slug);
        println!("title: {}", doc.title);
        println!("type: doc");
        println!("status: {}", doc.status);
        println!("branch: {branch}");
        println!(
            "created_at: {}",
            doc.created_at.format("%Y-%m-%dT%H:%M:%SZ")
        );
        println!(
            "updated_at: {}",
            doc.updated_at.format("%Y-%m-%dT%H:%M:%SZ")
        );
        println!("file: {}", doc.path.display());
        if !doc.description.is_empty() {
            println!("body:");
            for line in doc.description.lines() {
                println!("  {line}");
            }
        }
        return Ok(());
    }

    let sep = "─".repeat(60);
    println!("{sep}");
    println!("  ◇ DOC {}", doc.slug);
    println!("{sep}");
    println!("  {:14} {}", "Title:", doc.title);
    println!("  {:14} {}", "Status:", doc.status);
    println!("  {:14} {}", "UUID:", doc.id);
    println!(
        "  {:14} {}",
        "Created:",
        doc.created_at.format("%Y-%m-%d %H:%M UTC")
    );
    println!(
        "  {:14} {}",
        "Updated:",
        doc.updated_at.format("%Y-%m-%d %H:%M UTC")
    );
    println!("  {:14} {}", "File:", doc.path.display());
    if !doc.description.is_empty() {
        println!("{sep}");
        println!("{}", doc.description);
    }
    println!("{sep}");
    Ok(())
}

fn cmd_update(args: DocUpdateArgs) -> Result<()> {
    if args.title.is_none() && args.body.is_none() && !args.edit {
        bail!("Provide --title, --body, and/or --edit to update a doc");
    }

    let (repo_root, _, db, branch) = super::open_db()?;
    let doc = resolve_doc(&db, &repo_root, &args.id, &branch)?;
    let path = doc.path.clone();

    if args.edit {
        super::new::open_in_editor(&path)?;
        let updated = parser::parse_ticket_file(&path, &branch)?;
        ensure_doc_type(&updated)?;
        db.upsert_ticket(&updated)?;
        println!("Updated {}", updated.slug);
        return Ok(());
    }

    let mut ticket = parser::parse_ticket_file(&path, &branch)?;
    ensure_doc_type(&ticket)?;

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

pub fn resolve_doc_path(
    path_arg: &Option<PathBuf>,
    repo_root: &Path,
    config: &Config,
    slug: &str,
) -> Result<PathBuf> {
    let filename = format!("{slug}{DOC_EXTENSION}");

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

fn resolve_doc(
    db: &ticketry_core::Database,
    repo_root: &Path,
    id_or_slug: &str,
    branch: &str,
) -> Result<Ticket> {
    let ticket = super::status::resolve_ticket(db, repo_root, id_or_slug, branch)?;
    ensure_doc_type(&ticket)?;
    Ok(ticket)
}

fn ensure_doc_type(ticket: &Ticket) -> Result<()> {
    if ticket.ticket_type.as_deref() == Some(DOC_TYPE) {
        Ok(())
    } else {
        bail!("'{}' is not a doc entity", ticket.slug)
    }
}
