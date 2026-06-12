use anyhow::Result;
use clap::{Args, Subcommand};
use colored::Colorize;
use ticketry_core::{self, thread};

#[derive(Args)]
pub struct ThreadArgs {
    /// Ticket ID or slug
    pub id: String,

    /// Agent identity for perspective.
    /// Format: "Name <email>" or just "Name".
    /// Falls back to GIT_AUTHOR_NAME env var, then git config user.name.
    #[arg(short, long)]
    pub agent: Option<String>,

    /// Branch to look in (defaults to current branch)
    #[arg(short, long)]
    pub branch: Option<String>,

    /// Plain text output (no ANSI colours)
    #[arg(long)]
    pub plain: bool,

    #[command(subcommand)]
    pub cmd: ThreadCmd,
}

#[derive(Subcommand)]
pub enum ThreadCmd {
    /// Show the thread with word-level git-blame and perspective
    Show,

    /// View the full thread history (all commits, even after refactoring)
    History,
}

pub fn run(args: ThreadArgs) -> Result<()> {
    let (repo_root, _config, db, current_branch) = super::open_db()?;
    let branch = args.branch.unwrap_or(current_branch);

    let ticket = super::status::resolve_ticket(&db, &repo_root, &args.id, &branch)
        .map_err(|e| anyhow::anyhow!("Ticket '{}' not found on branch '{}': {}", args.id, branch, e))?;

    let rel_path = ticket
        .path
        .strip_prefix(&repo_root)
        .map_err(|_| anyhow::anyhow!("Ticket path is not within repo root"))?;
    let file_path = rel_path
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("Non-UTF-8 ticket path"))?;

    let (agent_name, _agent_email) = thread::resolve_agent_identity(args.agent.as_deref())?;

    match args.cmd {
        ThreadCmd::Show => {
            let spans = thread::word_level_blame(&repo_root, file_path)?;
            let utterances = thread::build_thread_view(&ticket.description, &spans, &agent_name);
            let is_assignee = thread::caller_is_assignee(&agent_name, ticket.assignee.as_deref());

            if args.plain {
                render_show_plain(&ticket, &utterances, &agent_name, is_assignee);
            } else {
                render_show_colored(&ticket, &utterances, &agent_name, is_assignee);
            }

            // Always show file path at the bottom
            if args.plain {
                println!("file: {}", ticket.path.display());
                println!("edit this file to contribute to the conversation");
            } else {
                println!("{} {}", "File:".dimmed(), ticket.path.display().to_string().dimmed());
                println!("  {}", "Edit this file to contribute to the conversation.".dimmed());
            }
        }

        ThreadCmd::History => {
            let snapshots = thread::thread_history(&repo_root, file_path)?;
            if args.plain {
                render_history_plain(&ticket, &snapshots);
            } else {
                render_history_colored(&ticket, &snapshots, &agent_name);
            }
        }
    }

    Ok(())
}

// ── Rendering: Thread Show ───────────────────────────────────────────────────

fn render_show_plain(ticket: &ticketry_core::Ticket, utterances: &[thread::Utterance], caller: &str, is_assignee: bool) {
    println!("ticket: {} {}", ticket.slug, ticket.title);
    println!("caller: {caller}");
    if let Some(ref a) = ticket.assignee {
        println!("assignee: {a}");
    }
    println!("utterance_count: {}", utterances.len());
    for (i, u) in utterances.iter().enumerate() {
        let role = if u.is_caller { "you" } else { &u.author };
        let flags = if is_assignee && u.needs_response { " (needs_response)" } else { "" };
        println!("utterance_{}:", i);
        println!("  author: {role}");
        println!("  commit: {}", u.commit_hash);
        println!("  timestamp: {}", u.timestamp);
        println!("  flags:{flags}");
        println!("  text: |");
        for line in u.text.lines() {
            println!("    {line}");
        }
    }
}

fn render_show_colored(ticket: &ticketry_core::Ticket, utterances: &[thread::Utterance], caller: &str, is_assignee: bool) {
    let sep = "─".repeat(60);

    println!("{}", sep.dimmed());
    println!(
        "  {} {}  {}",
        "Thread:".bold(),
        ticket.slug.cyan().bold(),
        ticket.title.bold(),
    );
    print!("  {} {}", "Viewing as".dimmed(), caller.cyan().bold());
    if let Some(ref a) = ticket.assignee {
        if is_assignee {
            println!("  {} {}", "(assignee:".dimmed(), format!("{a})").dimmed());
        } else {
            println!("  {} {}", "(assignee:".dimmed(), format!("{a})").dimmed());
        }
    } else {
        println!("  {}", "(no assignee)".dimmed());
    }
    println!("{}", sep.dimmed());

    if utterances.is_empty() {
        println!("  {}", "No thread content yet.".dimmed());
        return;
    }

    for u in utterances {
        println!("{}", sep.dimmed());
        if u.is_caller {
            println!("  {} {} {}", "[you]".dimmed(), u.author.cyan().bold(), u.timestamp.dimmed());
        } else {
            let response_indicator = if is_assignee && u.needs_response {
                " → needs your response".red().bold().to_string()
            } else {
                String::new()
            };
            println!(
                "  {} {} {}{}",
                u.author.cyan().bold(),
                u.timestamp.dimmed(),
                u.commit_hash[..8].dimmed(),
                response_indicator,
            );
        }
        println!();

        if u.is_caller {
            for line in u.text.lines() {
                println!("  {}", line.dimmed());
            }
        } else {
            for line in u.text.lines() {
                println!("  {line}");
            }
        }
    }
    println!("{}", sep.dimmed());
}

// ── Rendering: Thread History ────────────────────────────────────────────────

fn render_history_plain(ticket: &ticketry_core::Ticket, snapshots: &[thread::ThreadSnapshot]) {
    println!("ticket: {} {}", ticket.slug, ticket.title);
    println!("snapshot_count: {}", snapshots.len());
    for (i, s) in snapshots.iter().enumerate() {
        println!("snapshot_{}:", i);
        println!("  commit: {}", s.commit_hash);
        println!("  author: {}", s.author);
        println!("  date: {}", s.date);
        println!("  subject: {}", s.subject);
        if !s.body.is_empty() {
            println!("  body: |");
            for line in s.body.lines() {
                println!("    {line}");
            }
        }
    }
}

fn render_history_colored(
    ticket: &ticketry_core::Ticket,
    snapshots: &[thread::ThreadSnapshot],
    caller: &str,
) {
    let sep = "─".repeat(60);
    let caller_lower = caller.to_lowercase();

    println!("{}", sep.dimmed());
    println!(
        "  {} {}  {}",
        "Thread History:".bold(),
        ticket.slug.cyan().bold(),
        ticket.title.bold(),
    );
    println!("  {} {}", "Viewing as".dimmed(), caller.cyan().bold());
    println!("{}", sep.dimmed());

    if snapshots.is_empty() {
        println!("  {}", "No history available.".dimmed());
        return;
    }

    for s in snapshots {
        let kind_icon = if s.is_refactor { "📄" } else { "→" };
        let kind_label = if s.is_refactor { "REFACTOR → document mode" } else { "reply" };

        let is_caller = s.author.to_lowercase() == caller_lower;
        let author_display = if is_caller {
            format!("{} {}", "[you]".dimmed(), s.author.cyan())
        } else {
            s.author.cyan().bold().to_string()
        };

        println!("{}", sep.dimmed());
        println!(
            "  {}  {}  {}  {}  {}",
            kind_icon.bold(),
            kind_label.bold(),
            author_display,
            s.date.dimmed(),
            s.commit_hash[..8].dimmed(),
        );

        if !s.body.is_empty() {
            println!();
            for line in s.body.lines() {
                if is_caller {
                    println!("  {}", line.dimmed());
                } else {
                    println!("  {line}");
                }
            }
        }
    }
    println!("{}", sep.dimmed());
}
