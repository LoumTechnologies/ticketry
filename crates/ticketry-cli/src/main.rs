mod commands;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "ticketry", about = "Git-native ticket tracker", version)]
struct Cli {
    /// Increase log verbosity
    #[arg(short, long, global = true)]
    verbose: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Initialize ticketry in the current git repository
    Init,
    /// List tickets
    List(commands::list::ListArgs),
    /// Show a ticket
    Show(commands::show::ShowArgs),
    /// Create a new ticket
    New(commands::new::NewArgs),
    /// Open a ticket in $EDITOR
    Edit(commands::edit::EditArgs),
    /// Move a ticket to a different status
    Move(commands::move_::MoveArgs),
    /// Delete a ticket
    Delete(commands::delete::DeleteArgs),
    /// Milestone subcommands
    Milestone(commands::milestone::MilestoneArgs),
    /// Re-index tickets from the current branch into the database
    Index,
    /// Index tickets from all branches into the database
    Sync,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    ticketry_core::log::init(cli.verbose);

    match cli.command {
        Command::Init => commands::init::run(),
        Command::List(args) => commands::list::run(args),
        Command::Show(args) => commands::show::run(args),
        Command::New(args) => commands::new::run(args),
        Command::Edit(args) => commands::edit::run(args),
        Command::Move(args) => commands::move_::run(args),
        Command::Delete(args) => commands::delete::run(args),
        Command::Milestone(args) => commands::milestone::run(args),
        Command::Index => commands::index::run(),
        Command::Sync => commands::sync::run(),
    }
}
