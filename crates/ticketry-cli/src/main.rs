mod commands;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};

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
    /// List tickets.  Any status name works as a shortcut subcommand:
    /// `ticketry list done`, `ticketry list todo`, `ticketry list in-progress`, etc.
    /// Also supports `next` and `blocked` subcommands.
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
    Index(commands::sync::IndexArgs),
    /// Manage acceptance-criteria items
    Ac(commands::ac::AcArgs),
    /// Append a note to a ticket
    Note(commands::note::NoteArgs),
    /// Manage references on a ticket
    Ref(commands::refs::RefArgs),
    /// Set plan or final-summary on a ticket
    Set(commands::set::SetArgs),
    /// Archive completed tickets
    Archive(commands::archive::ArchiveArgs),
    /// Show kanban board
    Board(commands::board::BoardArgs),
    /// Launch the terminal UI (also starts web UI on http://127.0.0.1:7890)
    Ui,
    /// Configure the ticketry MCP server for AI coding agents
    McpSetup(commands::mcp_setup::McpSetupArgs),
    /// Run automatic fixes for detected issues
    Fix(commands::fix::FixArgs),
    /// Migrate tickets from old work/<status>/task-N.md format to new .task.md format
    Migrate,
    /// Find commits related to a ticket
    Commits(commands::commits::CommitsArgs),
    /// Thread Mode: agent-to-agent conversation via git blame
    Thread(commands::thread::ThreadArgs),
    /// Resolve depends_on slugs to UUIDs in ticket files
    FixDepends(FixDependsArgs),
    /// Normalize ticket references in markdown files (bare refs → links, stale links → correct paths)
    FixRefs(commands::fix_refs::FixRefsArgs),
    /// Enable, disable, or inspect automatic background indexing on git events
    Autoindex(commands::autoindex::AutoindexArgs),
}

#[derive(Args)]
struct FixDependsArgs {
    /// Ticket files to fix (paths relative to repo root)
    pub files: Vec<String>,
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
        Command::Index(args) => commands::sync::run(args),
        Command::Ac(args) => commands::ac::run(args),
        Command::Note(args) => commands::note::run(args),
        Command::Ref(args) => commands::refs::run(args),
        Command::Set(args) => commands::set::run(args),
        Command::Archive(args) => commands::archive::run(args),
        Command::Board(args) => commands::board::run(args),
        Command::Ui => ticketry_tui::run(),
        Command::McpSetup(args) => commands::mcp_setup::run(args),
        Command::Fix(args) => commands::fix::run(args),
        Command::Migrate => commands::migrate::run(),
        Command::Commits(args) => commands::commits::run(args),
        Command::Thread(args) => commands::thread::run(args),
        Command::Autoindex(args) => commands::autoindex::run(args),
        Command::FixDepends(args) => {
            let (repo_root, _config, db, branch) = commands::open_db_quiet()?;
            for file in &args.files {
                let path = repo_root.join(file);
                match db.normalize_depends_on_in_frontmatter(&branch, &path) {
                    Ok(true) => {
                        println!("  {file}: slugs resolved to UUIDs");
                        // Re-stage the modified file
                        let _ = std::process::Command::new("git")
                            .args(["add", file])
                            .current_dir(&repo_root)
                            .status();
                    }
                    Ok(false) => println!("  {file}: no changes needed"),
                    Err(e) => eprintln!("  {file}: error: {e}"),
                }
            }
            Ok(())
        }
        Command::FixRefs(args) => commands::fix_refs::run(args),
    }
}
