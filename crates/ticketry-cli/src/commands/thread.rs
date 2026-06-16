use anyhow::Result;
use clap::{Args, Subcommand};
use colored::Colorize;
use ticketry_core::{self, thread};

#[derive(Args)]
pub struct ThreadArgs {
    pub id: String,
    #[arg(short, long)]
    pub agent: Option<String>,
    #[arg(short, long)]
    pub branch: Option<String>,
    #[arg(long)]
    pub plain: bool,
    #[command(subcommand)]
    pub cmd: ThreadCmd,
}

#[derive(Subcommand)]
pub enum ThreadCmd {
    Show,
    History,
}

pub fn run(args: ThreadArgs) -> Result<()> {
    let (repo_root, _config, db, current_branch) = super::open_db()?;
    let branch = args.branch.unwrap_or(current_branch);

    let ticket =
        super::status::resolve_ticket(&db, &repo_root, &args.id, &branch).map_err(|e| {
            anyhow::anyhow!(
                "Ticket '{}' not found on branch '{}': {}",
                args.id,
                branch,
                e
            )
        })?;

    let file_path = ticketry_core::relative_utf8(&repo_root, &ticket.path)
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    let (agent_name, _agent_email) = thread::resolve_agent_identity(args.agent.as_deref())?;

    match args.cmd {
        ThreadCmd::Show => {
            let spans = thread::word_level_blame(&repo_root, file_path)?;
            let lines = thread::build_thread_lines(&ticket.description, &spans, &agent_name);
            let is_assignee = thread::caller_is_assignee(&agent_name, ticket.assignee.as_deref());

            if args.plain {
                render_show_plain(&ticket, &lines, &agent_name, is_assignee);
            } else {
                render_show_colored(&ticket, &lines, &agent_name, is_assignee);
            }

            if args.plain {
                println!(
                    "path: {}",
                    ticketry_core::relative(&repo_root, &ticket.path)
                );
                println!("file: {}", ticket.path.display());
                println!("edit this file to contribute to the conversation");
            } else {
                println!();
                println!(
                    "{} {}",
                    "Path:".dimmed(),
                    ticketry_core::relative(&repo_root, &ticket.path).dimmed()
                );
                println!(
                    "{} {}",
                    "File:".dimmed(),
                    ticket.path.display().to_string().dimmed()
                );
                println!(
                    "  {}",
                    "Edit this file to contribute to the conversation.".dimmed()
                );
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

// ── Thread Show — plain ─────────────────────────────────────────────────────

fn render_show_plain(
    ticket: &ticketry_core::Ticket,
    lines: &[thread::ThreadLine],
    caller: &str,
    is_assignee: bool,
) {
    println!("ticket: {} {}", ticket.slug, ticket.title);
    println!("caller: {caller}");
    if let Some(ref a) = ticket.assignee {
        println!("assignee: {a}");
    }
    println!("line_count: {}", lines.len());

    let mut last_author = String::new();
    for line in lines {
        if line.is_first && line.author != last_author {
            last_author = line.author.clone();
            let flags = if is_assignee && line.needs_response {
                " (needs_response)"
            } else {
                ""
            };
            let role = if line.is_caller { "you" } else { &line.author };
            println!(
                "utterance: author={role} commit={} ts={}{flags}",
                line.commit_hash, line.timestamp
            );
        }
        if !line.annotations.is_empty() {
            println!("  text: {}", line.text);
            for a in &line.annotations {
                let caret: String = (0..line.text.len())
                    .map(|i| {
                        if i >= a.start_col && i < a.end_col {
                            '^'
                        } else {
                            ' '
                        }
                    })
                    .collect();
                println!("  anno: {}  ({})", caret, a.author);
            }
        } else {
            println!("  text: {}", line.text);
        }
    }
}

// ── Thread Show — colored ───────────────────────────────────────────────────

fn render_show_colored(
    ticket: &ticketry_core::Ticket,
    lines: &[thread::ThreadLine],
    caller: &str,
    is_assignee: bool,
) {
    // Header
    println!(
        "{} {}  {}",
        "Thread:".bold(),
        ticket.slug.cyan().bold(),
        ticket.title.bold(),
    );
    print!("  {} {}", "Viewing as".dimmed(), caller.cyan().bold());
    if let Some(ref a) = ticket.assignee {
        println!("  {} {}", "(assignee:".dimmed(), format!("{a})").dimmed());
    } else {
        println!("  {}", "(no assignee)".dimmed());
    }
    println!();

    if lines.is_empty() {
        println!("  {}", "No thread content yet.".dimmed());
        return;
    }

    let mut last_author = String::new();
    for line in lines {
        // Gutter header on author change
        if line.is_first && line.author != last_author {
            last_author = line.author.clone();

            // Build header
            let author_display = if line.is_caller {
                format!("{} {}", "[you]".dimmed(), line.author.cyan())
            } else {
                line.author.cyan().bold().to_string()
            };

            let short_hash = &line.commit_hash[..line.commit_hash.len().min(8)];
            let ts_short = &line.timestamp[..line.timestamp.len().min(16)];

            let response = if is_assignee && line.needs_response {
                " → needs your response".red().bold().to_string()
            } else {
                String::new()
            };

            println!(
                "{}  {}  {}  {}{}",
                gutter_bar(line.is_caller),
                author_display,
                short_hash.dimmed(),
                ts_short.dimmed(),
                response,
            );
        }

        // Body line
        let bar = gutter_bar(line.is_caller);
        if line.text.is_empty() {
            println!("{bar}");
        } else if line.is_caller {
            println!("{bar} {}", line.text.dimmed());
        } else {
            println!("{bar} {}", line.text);
        }

        // Annotations for intra-line edits
        for a in &line.annotations {
            let caret: String = (0..line.text.len())
                .map(|i| {
                    if i >= a.start_col && i < a.end_col {
                        '^'
                    } else {
                        ' '
                    }
                })
                .collect();
            let label = if a.is_caller {
                format!(" {}", a.author).dimmed().to_string()
            } else {
                format!(" {}", a.author).yellow().to_string()
            };
            println!(
                "{bar} {}{}",
                " ".dimmed(),
                format!("{caret}{label}").yellow()
            );
        }
    }
}

fn gutter_bar(is_caller: bool) -> String {
    if is_caller {
        "┊".dimmed().to_string()
    } else {
        "│".to_string()
    }
}

// ── Thread History ───────────────────────────────────────────────────────────

fn render_history_plain(ticket: &ticketry_core::Ticket, snapshots: &[thread::ThreadSnapshot]) {
    println!("ticket: {} {}", ticket.slug, ticket.title);
    println!("snapshot_count: {}", snapshots.len());
    for (i, s) in snapshots.iter().enumerate() {
        let kind = classify_commit(&s.subject, s.is_refactor);
        println!("snapshot_{}:", i);
        println!("  commit: {}", s.commit_hash);
        println!("  author: {}", s.author);
        println!("  date: {}", s.date);
        println!("  kind: {kind}");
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
    let caller_lower = caller.to_lowercase();

    println!(
        "{} {}  {}",
        "Thread History:".bold(),
        ticket.slug.cyan().bold(),
        ticket.title.bold(),
    );
    println!("  {} {}", "Viewing as".dimmed(), caller.cyan().bold());
    println!();

    if snapshots.is_empty() {
        println!("  {}", "No history available.".dimmed());
        return;
    }

    for s in snapshots {
        let kind = classify_commit(&s.subject, s.is_refactor);
        let is_caller = s.author.to_lowercase() == caller_lower;

        let author_display = if is_caller {
            format!("{} {}", "[you]".dimmed(), s.author.cyan())
        } else {
            s.author.cyan().bold().to_string()
        };

        let short_hash = &s.commit_hash[..s.commit_hash.len().min(8)];

        println!(
            "{}  {}  {}  {}  {}",
            kind.cyan(),
            author_display,
            short_hash.dimmed(),
            s.date[..s.date.len().min(16)].dimmed(),
            s.subject.dimmed(),
        );

        if !s.body.is_empty() {
            for line in s.body.lines() {
                if is_caller {
                    println!("  │ {}", line.dimmed());
                } else {
                    println!("  │ {line}");
                }
            }
            println!("  │");
        }
    }
}

fn classify_commit(subject: &str, is_refactor: bool) -> &'static str {
    if is_refactor {
        return "📄 refactor→doc";
    }
    let lower = subject.to_lowercase();
    if lower.contains("create ticket") {
        "◆ create"
    } else if lower.contains("thread reply") {
        "→ reply"
    } else if lower.contains("set status") || lower.contains("move") {
        "⇢ status"
    } else {
        "· update"
    }
}
