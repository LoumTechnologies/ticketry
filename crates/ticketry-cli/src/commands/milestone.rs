use anyhow::{bail, Result};
use clap::{Args, Subcommand};
use ticketry_core::{parser, TicketFilter};

#[derive(Args)]
pub struct MilestoneArgs {
    #[command(subcommand)]
    pub subcommand: MilestoneCmd,
}

#[derive(Subcommand)]
pub enum MilestoneCmd {
    /// Create a new milestone
    New(MilestoneNewArgs),
    /// List all milestones
    List,
    /// Show a milestone and its tickets
    Show(MilestoneShowArgs),
    /// Add a ticket to a milestone
    Add(MilestoneAddArgs),
    /// Remove a ticket from a milestone
    Remove(MilestoneRemoveArgs),
}

#[derive(Args)]
pub struct MilestoneNewArgs {
    pub title: String,
    #[arg(short, long)]
    pub status: Option<String>,
    /// Emit machine-readable JSON describing the created milestone.
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct MilestoneShowArgs {
    pub id: String,
}

#[derive(Args)]
pub struct MilestoneAddArgs {
    pub ticket_id: String,
    pub milestone_id: String,
}

#[derive(Args)]
pub struct MilestoneRemoveArgs {
    pub ticket_id: String,
    pub milestone_id: String,
}

pub fn run(args: MilestoneArgs) -> Result<()> {
    match args.subcommand {
        MilestoneCmd::New(a) => cmd_new(a),
        MilestoneCmd::List => cmd_list(),
        MilestoneCmd::Show(a) => cmd_show(a),
        MilestoneCmd::Add(a) => cmd_add(a),
        MilestoneCmd::Remove(a) => cmd_remove(a),
    }
}

fn cmd_new(args: MilestoneNewArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;

    let status = args
        .status
        .unwrap_or_else(|| config.statuses.default.clone());

    if !config.is_valid_status(&status) {
        bail!("Invalid status '{}'", status);
    }

    let slug = config.next_slug(&db, &branch, true, None)?;
    let dir = config.default_ticket_dir(&repo_root);
    std::fs::create_dir_all(&dir)?;
    let file_path = dir.join(format!("{slug}.task.md"));

    let content = parser::new_ticket_content(
        &slug,
        &status,
        None,
        false,
        &args.title,
        &[],
        &[],
        &[],
        Some("milestone"),
        None,
    )?;
    std::fs::write(&file_path, &content)?;

    let ticket = parser::parse_ticket_file(&file_path, &branch)?;
    db.upsert_ticket(&ticket)?;

    if args.json {
        let obj = serde_json::json!({
            "id": &ticket.id,
            "slug": &slug,
            "path": ticketry_core::relative(&repo_root, &file_path),
            "full_path": ticketry_core::absolute(&file_path),
        });
        println!("{}", serde_json::to_string(&obj)?);
    } else {
        println!(
            "Created milestone {} ({}) — {}",
            slug,
            &ticket.id,
            file_path.display()
        );

        // Warn if body is below min_body threshold.
        // Note: only top-level `new.rs` exports check_min_body; we inline the same logic here
        // since milestone creation uses the same config.
        if let Some(min) = config.ticket.min_body {
            let trimmed = ticket.description.trim();
            if trimmed.len() < min {
                eprintln!(
                    "Warning: milestone '{}' body is {} chars (minimum is {}). \
                     Consider adding a description.",
                    slug,
                    trimmed.len(),
                    min
                );
            }
        }
    }

    Ok(())
}

fn cmd_list() -> Result<()> {
    let (_, _, db, branch) = super::open_db()?;
    let milestones = db.query_tickets(&TicketFilter {
        branch: Some(branch.clone()),
        is_milestone: Some(true),
        ..Default::default()
    })?;

    if milestones.is_empty() {
        println!("No milestones.");
        return Ok(());
    }

    for m in &milestones {
        println!("  ◆ {:20} [{}] {}", m.id, m.status, m.title);
    }
    Ok(())
}

fn cmd_show(args: MilestoneShowArgs) -> Result<()> {
    let (_, _, db, branch) = super::open_db()?;

    // task-128: accept a milestone reference that may be a slug (e.g.
    // `milestone-1`) or a UUID. Resolve the slug to its UUID first; fall back to
    // treating the reference as a UUID. The membership query below joins on the
    // milestone UUID, so we must use the resolved id — passing the raw slug
    // silently returns no member tickets.
    let milestone = match db.resolve_milestone_slug(&branch, &args.id)? {
        Some(uuid) => db.get_ticket(&uuid, &branch)?,
        None => match db.get_ticket(&args.id, &branch) {
            Ok(t) if t.is_milestone => t,
            Ok(_) => bail!("'{}' is not a milestone", args.id),
            Err(ticketry_core::Error::NotFound(_)) => {
                bail!("Milestone '{}' not found", args.id)
            }
            Err(e) => return Err(e.into()),
        },
    };

    println!(
        "◆ {} — {} [{}]",
        milestone.id, milestone.title, milestone.status
    );

    let tickets = db.query_tickets(&TicketFilter {
        branch: Some(branch),
        milestone_id: Some(milestone.id.clone()),
        is_milestone: Some(false),
        ..Default::default()
    })?;

    if tickets.is_empty() {
        println!("  (no tickets)");
    } else {
        for t in &tickets {
            println!("  {} [{}] {}", t.id, t.status, t.title);
        }
    }
    Ok(())
}

fn cmd_add(args: MilestoneAddArgs) -> Result<()> {
    let (_repo_root, _config, db, branch) = super::open_db()?;

    let mut ticket = match db.get_ticket(&args.ticket_id, &branch) {
        Ok(t) => t,
        Err(_) => bail!("Ticket '{}' not found", args.ticket_id),
    };
    if ticket.is_milestone {
        bail!("Cannot add a milestone to another milestone");
    }
    match db.get_ticket(&args.milestone_id, &branch) {
        Ok(t) if t.is_milestone => {}
        Ok(_) => bail!("'{}' is not a milestone", args.milestone_id),
        Err(_) => bail!("Milestone '{}' not found", args.milestone_id),
    }

    let already_contained = ticket
        .relations
        .get("contains")
        .is_some_and(|c| c.contains(&args.milestone_id));
    if already_contained {
        println!("Ticket already in milestone '{}'", args.milestone_id);
        return Ok(());
    }

    // Membership is written canonically as `relations.contains` (see
    // new.rs). Writing the legacy top-level `milestones:` list silently
    // fails to link the ticket and trips the MILESTONE_MIGRATION health warning.
    let contained = ticket.relations.entry("contains".to_string()).or_default();
    if !contained.contains(&args.milestone_id) {
        contained.push(args.milestone_id.clone());
    }
    let content = parser::render_ticket(&ticket)?;
    std::fs::write(&ticket.path, &content)?;

    let refreshed = parser::parse_ticket_file(&ticket.path, &branch)?;
    db.upsert_ticket(&refreshed)?;

    println!(
        "Added '{}' to milestone '{}'",
        args.ticket_id, args.milestone_id
    );
    Ok(())
}

fn cmd_remove(args: MilestoneRemoveArgs) -> Result<()> {
    let (_repo_root, _config, db, branch) = super::open_db()?;

    let mut ticket = match db.get_ticket(&args.ticket_id, &branch) {
        Ok(t) => t,
        Err(_) => bail!("Ticket '{}' not found", args.ticket_id),
    };

    if let Some(contained) = ticket.relations.get_mut("contains") {
        contained.retain(|m| m != &args.milestone_id);
        if contained.is_empty() {
            ticket.relations.remove("contains");
        }
    }
    let content = parser::render_ticket(&ticket)?;
    std::fs::write(&ticket.path, &content)?;

    let refreshed = parser::parse_ticket_file(&ticket.path, &branch)?;
    db.upsert_ticket(&refreshed)?;

    println!(
        "Removed '{}' from milestone '{}'",
        args.ticket_id, args.milestone_id
    );
    Ok(())
}
