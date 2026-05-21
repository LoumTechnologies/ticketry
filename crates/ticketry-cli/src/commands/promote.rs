use anyhow::{bail, Result};
use clap::Args;

#[derive(Args)]
pub struct PromoteArgs {
    /// Ticket ID to promote
    pub id: String,
}

pub fn run(args: PromoteArgs) -> Result<()> {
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
            super::move_::apply_move(&ticket, s, &work_dir, &config, &db, &branch)?;
            println!("Promoted {} from '{}' → '{}'", args.id, ticket.status, s);
        }
    }
    Ok(())
}
