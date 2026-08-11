use clap::{Args, Parser, Subcommand};

#[derive(Parser)]
#[command(name = "ticketry", about = "Git-native ticket tracker", version)]
pub struct Cli {
    /// Increase log verbosity
    #[arg(short, long, global = true)]
    pub verbose: bool,

    /// Suppress health-check warnings printed after each command
    /// (errors are always shown). Can also be set via TICKETRY_QUIET=1.
    #[arg(
        long,
        global = true,
        env = "TICKETRY_QUIET",
        value_parser = clap::builder::BoolishValueParser::new()
    )]
    pub quiet: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Initialize ticketry in the current git repository
    Init(super::commands::init::InitArgs),
    /// List tickets.  Any status name works as a shortcut subcommand:
    /// `ticketry list done`, `ticketry list todo`, `ticketry list in-progress`, etc.
    /// Also supports `next` and `blocked` subcommands.
    List(super::commands::list::ListArgs),
    /// Show a ticket
    Show(super::commands::show::ShowArgs),
    /// Show or change the status of a ticket
    Status(super::commands::status::StatusArgs),
    /// Create a new ticket
    New(super::commands::new::NewArgs),
    /// Open a ticket in $EDITOR
    Edit(super::commands::edit::EditArgs),
    /// Move a ticket to a different status (deprecated: use `status`)
    #[command(hide = true)]
    Move(super::commands::move_::MoveArgs),
    /// Delete a ticket
    Delete(super::commands::delete::DeleteArgs),
    /// Milestone subcommands
    Milestone(super::commands::milestone::MilestoneArgs),
    /// Apply a declarative YAML plan (milestone + tickets + dependency edges)
    Plan(super::commands::plan::PlanArgs),
    /// Documentation entity subcommands
    Doc(super::commands::doc::DocArgs),
    /// Architectural decision record subcommands
    Decision(super::commands::decision::DecisionArgs),
    /// Re-index all branches and worktrees into the database
    Index(super::commands::sync::IndexArgs),
    /// Manage acceptance-criteria items
    Ac(super::commands::ac::AcArgs),
    /// Append a note to a ticket
    Note(super::commands::note::NoteArgs),
    /// Manage references on a ticket
    Ref(super::commands::refs::RefArgs),
    /// Set plan or final-summary on a ticket
    Set(super::commands::set::SetArgs),
    /// Get or set a custom YAML frontmatter field on a ticket
    /// (e.g. `ticketry field task-42 preferred-model opus`)
    Field(super::commands::field::FieldArgs),
    /// Archive completed tickets
    Archive(super::commands::archive::ArchiveArgs),
    /// Show kanban board
    Board(super::commands::board::BoardArgs),
    /// Launch the terminal UI (also starts web UI on http://127.0.0.1:7890)
    Ui,
    /// Configure the ticketry MCP server for AI coding agents
    McpSetup(super::commands::mcp_setup::McpSetupArgs),
    /// Run automatic fixes for detected issues
    Fix(super::commands::fix::FixArgs),
    /// Migrate tickets from old work/<status>/task-N.md format to new .task.md format
    Migrate,
    /// Find commits related to a ticket
    Commits(super::commands::commits::CommitsArgs),
    /// Thread Mode: agent-to-agent conversation via git blame
    Thread(super::commands::thread::ThreadArgs),
    /// Resolve depends_on slugs to UUIDs in ticket files
    FixDepends(FixDependsArgs),
    /// Enable, disable, or inspect automatic background indexing on git events
    Autoindex(super::commands::autoindex::AutoindexArgs),
    /// Print or install a Markdown module describing configured ticket types and field schemas
    Agents(super::commands::agents::AgentsArgs),
    /// Generate shell completion scripts for bash, zsh, or fish
    Completions(super::commands::completions::CompletionsArgs),
    /// Update ticketry to the latest published release
    Update(super::commands::update::UpdateArgs),
}

#[derive(Args)]
pub struct FixDependsArgs {
    /// Ticket files to fix (paths relative to repo root)
    pub files: Vec<String>,
}
