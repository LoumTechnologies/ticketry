use anyhow::Result;
use clap::Args;
use ticketry_core::TicketFilter;

const ARCHIVED_STATUS: &str = "archived";

#[derive(Args)]
pub struct ArchiveArgs {
    /// Source status to archive (default: done)
    #[arg(short, long, default_value = "done")]
    pub from: String,

    /// Preview what would be archived without making changes
    #[arg(long)]
    pub dry_run: bool,
}

pub fn run(args: ArchiveArgs) -> Result<()> {
    let (repo_root, mut config, db, branch) = super::open_db()?;
    let work_dir = repo_root.join("work");

    let filter = TicketFilter {
        branch: Some(branch.clone()),
        status: Some(args.from.clone()),
        ..Default::default()
    };
    let tickets = db.query_tickets(&filter)?;

    if tickets.is_empty() {
        println!("No '{}' tickets to archive.", args.from);
        return Ok(());
    }

    if args.dry_run {
        println!("Would archive {} ticket(s):", tickets.len());
        for t in &tickets {
            println!("  {} — {}", t.id, t.title);
        }
        return Ok(());
    }

    ensure_archived_status(&repo_root, &mut config)?;

    let mut count = 0;
    for t in &tickets {
        super::move_::apply_move(t, ARCHIVED_STATUS, &work_dir, &config, &db, &branch)?;
        println!("Archived {} — {}", t.id, t.title);
        count += 1;
    }

    println!("\nArchived {count} ticket(s).");
    Ok(())
}

fn ensure_archived_status(
    repo_root: &std::path::Path,
    config: &mut ticketry_core::Config,
) -> Result<()> {
    if config.is_valid_status(ARCHIVED_STATUS) {
        return Ok(());
    }

    config.statuses.list.push(ARCHIVED_STATUS.to_string());

    let work_dir = repo_root.join("work");
    let config_path = work_dir.join("config.toml");
    let content = toml::to_string_pretty(config)?;
    std::fs::write(&config_path, content)?;

    std::fs::create_dir_all(work_dir.join(ARCHIVED_STATUS))?;

    println!("Added 'archived' status to work/config.toml");
    Ok(())
}
