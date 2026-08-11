mod cli;
mod commands;

use anyhow::Result;
use clap::Parser;

use cli::{Cli, Command};

fn main() -> Result<()> {
    let cli = Cli::parse();
    ticketry_core::log::init(cli.verbose);
    commands::set_quiet(cli.quiet);

    match cli.command {
        Command::Init(args) => commands::init::run(args),
        Command::List(args) => commands::list::run(args),
        Command::Show(args) => commands::show::run(args),
        Command::Status(args) => commands::status::run(args),
        Command::New(args) => commands::new::run(args),
        Command::Edit(args) => commands::edit::run(args),
        Command::Move(args) => commands::move_::run(args),
        Command::Delete(args) => commands::delete::run(args),
        Command::Milestone(args) => commands::milestone::run(args),
        Command::Plan(args) => commands::plan::run(args),
        Command::Doc(args) => commands::doc::run(args),
        Command::Decision(args) => commands::decision::run(args),
        Command::Index(args) => commands::sync::run(args),
        Command::Ac(args) => commands::ac::run(args),
        Command::Note(args) => commands::note::run(args),
        Command::Ref(args) => commands::refs::run(args),
        Command::Set(args) => commands::set::run(args),
        Command::Field(args) => commands::field::run(args),
        Command::Archive(args) => commands::archive::run(args),
        Command::Board(args) => commands::board::run(args),
        Command::Ui => ticketry_tui::run(),
        Command::McpSetup(args) => commands::mcp_setup::run(args),
        Command::Fix(args) => commands::fix::run(args),
        Command::Migrate => commands::migrate::run(),
        Command::Commits(args) => commands::commits::run(args),
        Command::Thread(args) => commands::thread::run(args),
        Command::Autoindex(args) => commands::autoindex::run(args),
        Command::Agents(args) => commands::agents::run(args),
        Command::Completions(args) => commands::completions::run(args),
        Command::Update(args) => commands::update::run(args),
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
    }
}
