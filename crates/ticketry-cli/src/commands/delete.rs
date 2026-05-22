use anyhow::Result;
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
    let (repo_root, _, db, branch) = super::open_db()?;

    let ticket = super::get_ticket_or_import(&db, &repo_root, &args.id, &branch)
        .map_err(|_| anyhow::anyhow!("Ticket '{}' not found on branch '{}'", args.id, branch))?;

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
