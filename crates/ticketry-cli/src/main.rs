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
    /// Show or change the status of a ticket
    Status(commands::status::StatusArgs),
    /// Create a new ticket
    New(commands::new::NewArgs),
    /// Open a ticket in $EDITOR
    Edit(commands::edit::EditArgs),
    /// Move a ticket to a different status (deprecated: use `status`)
    #[command(hide = true)]
    Move(commands::move_::MoveArgs),
    /// Delete a ticket
    Delete(commands::delete::DeleteArgs),
    /// Milestone subcommands
    Milestone(commands::milestone::MilestoneArgs),
    /// Re-index all branches and worktrees into the database
    Index,
    /// Manage acceptance-criteria items
    Ac(commands::ac::AcArgs),
    /// Append a note to a ticket
    Note(commands::note::NoteArgs),
    /// Show tickets with no unfinished dependencies
    Next(commands::next::NextArgs),
    /// Show blocked tickets
    Blocked(commands::blocked::BlockedArgs),
    /// Manage references on a ticket
    Ref(commands::refs::RefArgs),
    /// Set plan or final-summary on a ticket
    Set(commands::set::SetArgs),
    /// Advance a ticket to the next status
    Promote(commands::promote::PromoteArgs),
    /// Move a ticket back to the previous status
    Demote(commands::demote::DemoteArgs),
    /// Search tickets by title and description
    Search(commands::search::SearchArgs),
    /// Archive completed tickets
    Archive(commands::archive::ArchiveArgs),
    /// Show kanban board
    Board(commands::board::BoardArgs),
    /// Launch the terminal UI (also starts web UI on http://127.0.0.1:7890)
    Ui,
    /// Configure the ticketry MCP server for AI coding agents
    McpSetup(commands::mcp_setup::McpSetupArgs),
    /// Run automatic fixes for detected issues
    Fix,
    /// Migrate tickets from old work/<status>/task-N.md format to new .task.md format
    Migrate,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    ticketry_core::log::init(cli.verbose);

    match cli.command {
        Command::Init => commands::init::run(),
        Command::List(args) => commands::list::run(args),
        Command::Show(args) => commands::show::run(args),
        Command::Status(args) => commands::status::run(args),
        Command::New(args) => commands::new::run(args),
        Command::Edit(args) => commands::edit::run(args),
        Command::Move(args) => commands::move_::run(args),
        Command::Delete(args) => commands::delete::run(args),
        Command::Milestone(args) => commands::milestone::run(args),
        Command::Index => commands::sync::run(),
        Command::Ac(args) => commands::ac::run(args),
        Command::Note(args) => commands::note::run(args),
        Command::Next(args) => commands::next::run(args),
        Command::Blocked(args) => commands::blocked::run(args),
        Command::Ref(args) => commands::refs::run(args),
        Command::Set(args) => commands::set::run(args),
        Command::Promote(args) => commands::promote::run(args),
        Command::Demote(args) => commands::demote::run(args),
        Command::Search(args) => commands::search::run(args),
        Command::Archive(args) => commands::archive::run(args),
        Command::Board(args) => commands::board::run(args),
        Command::Ui => ticketry_tui::run(),
        Command::McpSetup(args) => commands::mcp_setup::run(args),
        Command::Fix => commands::fix::run(),
        Command::Migrate => commands::migrate::run(),
    }
}
