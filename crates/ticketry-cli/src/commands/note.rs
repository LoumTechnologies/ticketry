use anyhow::{bail, Result};
use chrono::Utc;
use clap::{Args, Subcommand};
use ticketry_core::parser;

#[derive(Args)]
pub struct NoteArgs {
    /// Ticket ID
    pub id: String,

    #[command(subcommand)]
    pub cmd: NoteCmd,
}

#[derive(Subcommand)]
pub enum NoteCmd {
    /// Append a timestamped note
    Append {
        /// Note text (use '-' to read from stdin)
        text: String,
    },
}

pub fn run(args: NoteArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;
    let work_dir = repo_root.join("work");

    let ticket = match db.get_ticket(&args.id, &branch) {
        Ok(t) => t,
        Err(ticketry_core::Error::NotFound(_)) => {
            bail!("Ticket '{}' not found on branch '{}'", args.id, branch)
        }
        Err(e) => return Err(e.into()),
    };

    let mut ticket = parser::parse_ticket_file(&ticket.path, &work_dir, &branch, &config)?;

    match args.cmd {
        NoteCmd::Append { text } => {
            let body = read_text_or_stdin(&text)?;
            let now = Utc::now();
            let entry = format!("{}: {}", now.format("%Y-%m-%d %H:%M UTC"), body.trim());
            ticket.notes.push(entry.clone());
            ticket.updated_at = now;
            let content = parser::render_ticket(&ticket);
            std::fs::write(&ticket.path, content)?;
            db.upsert_ticket(&ticket)?;
            println!("Note appended: {entry}");
        }
    }

    Ok(())
}

pub fn read_text_or_stdin(text: &str) -> Result<String> {
    if text == "-" {
        use std::io::Read;
        let mut buf = String::new();
        std::io::stdin().read_to_string(&mut buf)?;
        Ok(buf)
    } else {
        Ok(text.to_string())
    }
}
