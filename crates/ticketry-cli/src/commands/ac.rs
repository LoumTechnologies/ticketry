use anyhow::{bail, Result};
use chrono::Utc;
use clap::{Args, Subcommand};
use ticketry_core::{parser, ticket::AcItem};

#[derive(Args)]
pub struct AcArgs {
    /// Ticket ID
    pub id: String,

    #[command(subcommand)]
    pub cmd: AcCmd,
}

#[derive(Subcommand)]
pub enum AcCmd {
    /// Add an acceptance-criteria item
    Add {
        /// Item text
        text: String,
    },
    /// Mark an item done (1-based index)
    Check {
        /// Item number shown in `ticketry show`
        n: usize,
    },
    /// Mark an item not done (1-based index)
    Uncheck {
        /// Item number shown in `ticketry show`
        n: usize,
    },
    /// Remove an item (1-based index)
    Rm {
        /// Item number shown in `ticketry show`
        n: usize,
    },
}

pub fn run(args: AcArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;
    let work_dir = repo_root.join("work");

    let ticket = match db.get_ticket(&args.id, &branch) {
        Ok(t) => t,
        Err(ticketry_core::Error::NotFound(_)) => {
            bail!("Ticket '{}' not found on branch '{}'", args.id, branch)
        }
        Err(e) => return Err(e.into()),
    };

    // Re-parse from file so we have the latest on-disk state.
    let mut ticket = parser::parse_ticket_file(&ticket.path, &work_dir, &branch, &config)?;

    match args.cmd {
        AcCmd::Add { text } => {
            ticket.acceptance_criteria.push(AcItem { text: text.clone(), done: false });
            ticket.updated_at = Utc::now();
            let content = parser::render_ticket(&ticket);
            std::fs::write(&ticket.path, content)?;
            db.upsert_ticket(&ticket)?;
            println!("Added AC item: {text}");
        }

        AcCmd::Check { n } => {
            let item = get_ac_item_mut(&mut ticket.acceptance_criteria, n)?;
            item.done = true;
            let text = item.text.clone();
            ticket.updated_at = Utc::now();
            let content = parser::render_ticket(&ticket);
            std::fs::write(&ticket.path, content)?;
            db.upsert_ticket(&ticket)?;
            println!("Checked: {text}");
        }

        AcCmd::Uncheck { n } => {
            let item = get_ac_item_mut(&mut ticket.acceptance_criteria, n)?;
            item.done = false;
            let text = item.text.clone();
            ticket.updated_at = Utc::now();
            let content = parser::render_ticket(&ticket);
            std::fs::write(&ticket.path, content)?;
            db.upsert_ticket(&ticket)?;
            println!("Unchecked: {text}");
        }

        AcCmd::Rm { n } => {
            if n == 0 || n > ticket.acceptance_criteria.len() {
                bail!(
                    "Item {} out of range (ticket has {} AC items)",
                    n,
                    ticket.acceptance_criteria.len()
                );
            }
            let removed = ticket.acceptance_criteria.remove(n - 1);
            ticket.updated_at = Utc::now();
            let content = parser::render_ticket(&ticket);
            std::fs::write(&ticket.path, content)?;
            db.upsert_ticket(&ticket)?;
            println!("Removed: {}", removed.text);
        }
    }

    Ok(())
}

fn get_ac_item_mut(items: &mut [AcItem], n: usize) -> Result<&mut AcItem> {
    if n == 0 || n > items.len() {
        bail!("Item {} out of range (ticket has {} AC items)", n, items.len());
    }
    Ok(&mut items[n - 1])
}
