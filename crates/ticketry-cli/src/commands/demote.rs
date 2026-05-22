use anyhow::{bail, Result};
use clap::Args;

#[derive(Args)]
pub struct DemoteArgs {
    /// Ticket ID to demote
    pub id: String,
}

pub fn run(args: DemoteArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;

    let ticket = super::get_ticket_or_import(&db, &repo_root, &args.id, &branch)
        .map_err(|_| anyhow::anyhow!("Ticket '{}' not found on branch '{}'", args.id, branch))?;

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
            super::move_::apply_move(&ticket, s, &db, &branch)?;
            println!("Demoted {} from '{}' → '{}'", args.id, ticket.status, s);
        }
    }
    Ok(())
}
