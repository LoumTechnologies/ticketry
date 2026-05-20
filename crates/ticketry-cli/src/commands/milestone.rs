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
    let work_dir = repo_root.join("work");

    let status = args
        .status
        .unwrap_or_else(|| config.statuses.default.clone());

    if !config.is_valid_status(&status) {
        bail!("Invalid status '{}'", status);
    }

    let id = parser::next_milestone_id(&work_dir, &config)?;
    let status_dir = work_dir.join(&status);
    std::fs::create_dir_all(&status_dir)?;
    let file_path = status_dir.join(format!("{id}.md"));

    let content = parser::new_ticket_content(&args.title, &[], &[], &[]);
    std::fs::write(&file_path, &content)?;

    let ticket = parser::parse_ticket_file(&file_path, &work_dir, &branch, &config)?;
    db.upsert_ticket(&ticket)?;

    println!("Created milestone {} — {}", id, file_path.display());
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

    let milestone = match db.get_ticket(&args.id, &branch) {
        Ok(t) if t.is_milestone => t,
        Ok(_) => bail!("'{}' is not a milestone", args.id),
        Err(ticketry_core::Error::NotFound(_)) => {
            bail!("Milestone '{}' not found", args.id)
        }
        Err(e) => return Err(e.into()),
    };

    println!("◆ {} — {} [{}]", milestone.id, milestone.title, milestone.status);

    let tickets = db.query_tickets(&TicketFilter {
        branch: Some(branch),
        milestone_id: Some(args.id.clone()),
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
    let (repo_root, config, db, branch) = super::open_db()?;
    let work_dir = repo_root.join("work");

    let mut ticket = match db.get_ticket(&args.ticket_id, &branch) {
        Ok(t) => t,
        Err(_) => bail!("Ticket '{}' not found", args.ticket_id),
    };
    if ticket.is_milestone {
        bail!("Cannot add a milestone to another milestone");
    }
    // Verify the milestone exists
    match db.get_ticket(&args.milestone_id, &branch) {
        Ok(t) if t.is_milestone => {}
        Ok(_) => bail!("'{}' is not a milestone", args.milestone_id),
        Err(_) => bail!("Milestone '{}' not found", args.milestone_id),
    }

    if ticket.milestones.contains(&args.milestone_id) {
        println!("Ticket already in milestone '{}'", args.milestone_id);
        return Ok(());
    }

    ticket.milestones.push(args.milestone_id.clone());
    let content = parser::render_ticket(&ticket);
    std::fs::write(&ticket.path, &content)?;
    db.upsert_ticket(&ticket)?;

    // Re-parse to get the canonical version
    let refreshed = parser::parse_ticket_file(&ticket.path, &work_dir, &branch, &config)?;
    db.upsert_ticket(&refreshed)?;

    println!("Added '{}' to milestone '{}'", args.ticket_id, args.milestone_id);
    Ok(())
}

fn cmd_remove(args: MilestoneRemoveArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;
    let work_dir = repo_root.join("work");

    let mut ticket = match db.get_ticket(&args.ticket_id, &branch) {
        Ok(t) => t,
        Err(_) => bail!("Ticket '{}' not found", args.ticket_id),
    };

    ticket.milestones.retain(|m| m != &args.milestone_id);
    let content = parser::render_ticket(&ticket);
    std::fs::write(&ticket.path, &content)?;

    let refreshed = parser::parse_ticket_file(&ticket.path, &work_dir, &branch, &config)?;
    db.upsert_ticket(&refreshed)?;

    println!(
        "Removed '{}' from milestone '{}'",
        args.ticket_id, args.milestone_id
    );
    Ok(())
}
