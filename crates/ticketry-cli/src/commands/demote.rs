use anyhow::{bail, Result};
use clap::Args;

#[derive(Args)]
pub struct DemoteArgs {
    /// Ticket ID to demote
    pub id: String,
}

pub fn run(args: DemoteArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;
    let work_dir = repo_root.join("work");

    let ticket = match db.get_ticket(&args.id, &branch) {
        Ok(t) => t,
        Err(ticketry_core::Error::NotFound(_)) => {
            bail!("Ticket '{}' not found on branch '{}'", args.id, branch)
        }
        Err(e) => return Err(e.into()),
    };

    let statuses = &config.statuses.list;
    let pos = statuses.iter().position(|s| s == &ticket.status);
    let prev_status = pos
        .filter(|&i| i > 0)
        .and_then(|i| statuses.get(i - 1))
        .map(|s| s.as_str());

    match prev_status {
        None => bail!(
            "Ticket '{}' is already at the first status ('{}'); cannot demote further",
            args.id,
            ticket.status
        ),
        Some(s) => {
            super::move_::apply_move(&ticket, s, &work_dir, &config, &db, &branch)?;
            println!("Demoted {} from '{}' → '{}'", args.id, ticket.status, s);
        }
    }
    Ok(())
}
