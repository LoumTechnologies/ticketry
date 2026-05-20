use anyhow::{bail, Result};
use clap::Args;

#[derive(Args)]
pub struct DeleteArgs {
    /// Ticket ID to delete
    pub id: String,

    /// Skip confirmation prompt
    #[arg(short, long)]
    pub yes: bool,
}

pub fn run(args: DeleteArgs) -> Result<()> {
    let (_, _, db, branch) = super::open_db()?;

    let ticket = match db.get_ticket(&args.id, &branch) {
        Ok(t) => t,
        Err(ticketry_core::Error::NotFound(_)) => {
            bail!("Ticket '{}' not found on branch '{}'", args.id, branch)
        }
        Err(e) => return Err(e.into()),
    };

    if !args.yes {
        eprint!(
            "Delete ticket '{}' ({})? [y/N] ",
            args.id, ticket.title
        );
        let mut input = String::new();
        std::io::stdin().read_line(&mut input)?;
        if !input.trim().eq_ignore_ascii_case("y") {
            println!("Aborted.");
            return Ok(());
        }
    }

    std::fs::remove_file(&ticket.path)?;
    db.delete_ticket(&args.id, &branch)?;

    println!("Deleted {}", args.id);
    Ok(())
}
