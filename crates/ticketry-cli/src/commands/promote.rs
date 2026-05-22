use anyhow::{bail, Result};
use clap::Args;

#[derive(Args)]
pub struct PromoteArgs {
    /// Ticket ID to promote
    pub id: String,
}

pub fn run(args: PromoteArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;

    let ticket = super::get_ticket_or_import(&db, &repo_root, &args.id, &branch)
        .map_err(|_| anyhow::anyhow!("Ticket '{}' not found on branch '{}'", args.id, branch))?;

    let statuses = &config.statuses.list;
    let pos = statuses.iter().position(|s| s == &ticket.status);
    let next_status = pos
        .and_then(|i| statuses.get(i + 1))
        .map(|s| s.as_str());

    match next_status {
        None => bail!(
            "Ticket '{}' is already at the last status ('{}'); cannot promote further",
            args.id,
            ticket.status
        ),
        Some(s) => {
            super::move_::apply_move(&ticket, s, &db, &branch)?;
            println!("Promoted {} from '{}' → '{}'", args.id, ticket.status, s);
        }
    }
    Ok(())
}
