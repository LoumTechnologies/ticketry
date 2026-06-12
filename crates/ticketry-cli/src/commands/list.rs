use anyhow::Result;
use clap::{Args, Subcommand};
use colored::Colorize;
use comfy_table::{presets::UTF8_BORDERS_ONLY, Cell, Color, Table};
use ticketry_core::db::{FieldFilter, SortSpec};
use ticketry_core::TicketFilter;

#[derive(Subcommand)]
pub enum ListCommand {
    /// Show tickets with no unfinished dependencies
    Next {
        /// Filter by milestone (slug or UUID)
        #[arg(short, long)]
        milestone: Option<String>,
        /// Filter by any field (e.g. -f "effort<=3")
        #[arg(short = 'f', long = "filter")]
        filter: Vec<String>,
        /// Sort by any field (prefix with - for descending)
        #[arg(short = 'S', long = "sort")]
        sort: Option<String>,
    },
    /// Show tickets waiting on dependencies
    Blocked {
        /// Filter by milestone (slug or UUID)
        #[arg(short, long)]
        milestone: Option<String>,
        /// Filter by any field (e.g. -f "effort<=3")
        #[arg(short = 'f', long = "filter")]
        filter: Vec<String>,
        /// Sort by any field (prefix with - for descending)
        #[arg(short = 'S', long = "sort")]
        sort: Option<String>,
    },
}

#[derive(Args)]
pub struct ListArgs {
    /// Search query (matched against title and description)
    #[arg(short = 'q', long = "query")]
    pub query: Option<String>,

    /// Filter by status
    #[arg(short, long)]
    pub status: Option<String>,

    /// Filter by assignee
    #[arg(short, long)]
    pub assignee: Option<String>,

    /// Filter by milestone ID
    #[arg(short, long)]
    pub milestone: Option<String>,

    /// Filter by label
    #[arg(short, long)]
    pub label: Option<String>,

    /// Filter by any field (e.g. -f "status=todo" -f "effort<=3")
    #[arg(short = 'f', long = "filter")]
    pub filter: Vec<String>,

    /// Sort by any field (prefix with - for descending, e.g. --sort priority or --sort -effort)
    #[arg(short = 'S', long = "sort")]
    pub sort: Option<String>,

    /// Show only milestones
    #[arg(long)]
    pub milestones_only: bool,

    /// Show only tickets (not milestones)
    #[arg(long)]
    pub tickets_only: bool,

    #[command(subcommand)]
    pub command: Option<ListCommand>,
}

pub fn run(args: ListArgs) -> Result<()> {
    match args.command {
        Some(ListCommand::Next { milestone, filter, sort }) => {
            run_next(milestone, filter, sort)
        }
        Some(ListCommand::Blocked { milestone, filter, sort }) => {
            run_blocked(milestone, filter, sort)
        }
        None => run_list(args),
    }
}

// ── Regular list ─────────────────────────────────────────────────────────────

fn run_list(args: ListArgs) -> Result<()> {
    let (repo_root, _, db, branch) = super::open_db()?;

    let milestone_id = resolve_milestone(&db, &branch, args.milestone.as_deref())?;

    let is_milestone = if args.milestones_only {
        Some(true)
    } else if args.tickets_only {
        Some(false)
    } else {
        None
    };

    let field_filters = parse_filters(&args.filter)?;
    let sort_by = args.sort.as_deref().map(SortSpec::parse);

    let query_text = args.query.clone();

    let filter = TicketFilter {
        status: args.status,
        assignee: args.assignee,
        milestone_id,
        label: args.label,
        is_milestone,
        search_query: args.query,
        field_filters,
        sort_by,
        ..Default::default()
    };

    let mut tickets = db.query_tickets(&filter)?;
    dedup_by_branch(&mut tickets, &branch);

    if tickets.is_empty() {
        if query_text.is_some() {
            println!("No tickets matching '{}'.", query_text.unwrap());
        } else {
            println!("No tickets found.");
        }
        return Ok(());
    }

    let other_count = tickets.iter().filter(|t| t.branch != branch).count();

    let mut table = Table::new();
    table.load_preset(UTF8_BORDERS_ONLY);
    table.set_header(vec![
        Cell::new("SLUG").fg(Color::Cyan),
        Cell::new("STATUS").fg(Color::Cyan),
        Cell::new("TITLE").fg(Color::Cyan),
        Cell::new("ASSIGNEE").fg(Color::Cyan),
        Cell::new("PRIORITY").fg(Color::Cyan),
        Cell::new("BRANCH").fg(Color::Cyan),
    ]);

    for t in &tickets {
        let priority = t
            .priority
            .as_ref()
            .map(|p| p.to_string())
            .unwrap_or_else(|| "-".into());
        let branch_cell = if t.branch == branch {
            Cell::new(&t.branch)
        } else {
            let info = foreign_branch_label(&repo_root, t);
            Cell::new(format!("{} ⬡", info)).fg(Color::Yellow)
        };
        table.add_row(vec![
            Cell::new(id_cell(t)),
            Cell::new(status_colored(&t.status)),
            Cell::new(&t.title),
            Cell::new(t.assignee.as_deref().unwrap_or("-")),
            Cell::new(priority),
            branch_cell,
        ]);
    }

    println!("{table}");
    let on_current = tickets.len() - other_count;
    if other_count > 0 {
        println!(
            "  {} ticket{} on {}, {} from other branches",
            on_current,
            if on_current == 1 { "" } else { "s" },
            branch.cyan(),
            other_count,
        );
        println!("  {} = ticket only on another branch, not on {}", "⬡".yellow(), branch.cyan());
    } else {
        println!(
            "  {} ticket{} on {}",
            tickets.len(),
            if tickets.len() == 1 { "" } else { "s" },
            branch.cyan()
        );
    }
    Ok(())
}

// ── Next (unblocked) ─────────────────────────────────────────────────────────

fn run_next(
    milestone: Option<String>,
    filter: Vec<String>,
    sort: Option<String>,
) -> Result<()> {
    let (repo_root, _, db, branch) = super::open_db()?;
    let milestone_id = resolve_milestone(&db, &branch, milestone.as_deref())?;
    let field_filters = parse_filters(&filter)?;
    let sort_by = sort.as_deref().map(SortSpec::parse);

    let mut tickets = db.query_unblocked(milestone_id.as_deref(), &field_filters, sort_by.as_ref())?;
    dedup_by_branch(&mut tickets, &branch);
    let slug_display = db.get_slug_display(&branch)?;

    if tickets.is_empty() {
        let scope = if milestone_id.is_some() { " in that milestone" } else { "" };
        println!("No unblocked tickets{scope}.");
        return Ok(());
    }

    let other_count = tickets.iter().filter(|t| t.branch != branch).count();

    let mut table = Table::new();
    table.load_preset(UTF8_BORDERS_ONLY);
    table.set_header(vec![
        Cell::new("SLUG").fg(Color::Cyan),
        Cell::new("STATUS").fg(Color::Cyan),
        Cell::new("TITLE").fg(Color::Cyan),
        Cell::new("BLOCKED BY").fg(Color::Cyan),
        Cell::new("BRANCH").fg(Color::Cyan),
    ]);

    for t in &tickets {
        let blocked_by = if t.depends_on.is_empty() {
            "-".to_string()
        } else {
            t.depends_on.iter()
                .map(|d| {
                    let label = slug_display.resolve(d);
                    format!("{} ✓", label)
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let branch_cell = if t.branch == branch {
            Cell::new(&t.branch)
        } else {
            let info = foreign_branch_label(&repo_root, t);
            Cell::new(format!("{} ⬡", info)).fg(Color::Yellow)
        };
        table.add_row(vec![
            Cell::new(id_cell(t)),
            Cell::new(status_colored(&t.status)),
            Cell::new(&t.title),
            Cell::new(blocked_by.dimmed()),
            branch_cell,
        ]);
    }

    println!("{table}");
    let on_current = tickets.len() - other_count;
    if other_count > 0 {
        println!(
            "  {} unblocked ticket{} on {}, {} from other branches",
            on_current,
            if on_current == 1 { "" } else { "s" },
            branch.cyan(),
            other_count,
        );
        println!("  {} = ticket only on another branch, not on {}", "⬡".yellow(), branch.cyan());
    } else {
        println!(
            "  {} unblocked ticket{} on {}",
            tickets.len(),
            if tickets.len() == 1 { "" } else { "s" },
            branch.cyan()
        );
    }
    Ok(())
}

// ── Blocked ──────────────────────────────────────────────────────────────────

fn run_blocked(
    milestone: Option<String>,
    filter: Vec<String>,
    sort: Option<String>,
) -> Result<()> {
    let (repo_root, _, db, branch) = super::open_db()?;
    let milestone_id = resolve_milestone(&db, &branch, milestone.as_deref())?;
    let field_filters = parse_filters(&filter)?;
    let sort_by = sort.as_deref().map(SortSpec::parse);

    let mut tickets = db.query_blocked(milestone_id.as_deref(), &field_filters, sort_by.as_ref())?;
    dedup_by_branch(&mut tickets, &branch);
    let slug_display = db.get_slug_display(&branch)?;

    if tickets.is_empty() {
        let scope = if milestone_id.is_some() { " in that milestone" } else { "" };
        println!("No blocked tickets{scope}.");
        return Ok(());
    }

    let other_count = tickets.iter().filter(|t| t.branch != branch).count();

    let mut table = Table::new();
    table.load_preset(UTF8_BORDERS_ONLY);
    table.set_header(vec![
        Cell::new("SLUG").fg(Color::Cyan),
        Cell::new("STATUS").fg(Color::Cyan),
        Cell::new("TITLE").fg(Color::Cyan),
        Cell::new("WAITING ON").fg(Color::Cyan),
        Cell::new("BRANCH").fg(Color::Cyan),
    ]);

    for t in &tickets {
        let waiting_on: String = if t.status == "blocked" && t.depends_on.is_empty() {
            "explicitly blocked".to_string()
        } else {
            t.depends_on
                .iter()
                .map(|d| slug_display.resolve(d))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let waiting_display = if waiting_on.is_empty() { "-".to_string() } else { waiting_on };
        let branch_cell = if t.branch == branch {
            Cell::new(&t.branch)
        } else {
            let info = foreign_branch_label(&repo_root, t);
            Cell::new(format!("{} ⬡", info)).fg(Color::Yellow)
        };
        table.add_row(vec![
            Cell::new(id_cell(t)),
            Cell::new(status_colored(&t.status)),
            Cell::new(&t.title),
            Cell::new(waiting_display.red()),
            branch_cell,
        ]);
    }

    println!("{table}");
    let on_current = tickets.len() - other_count;
    if other_count > 0 {
        println!(
            "  {} blocked ticket{} on {}, {} from other branches",
            on_current,
            if on_current == 1 { "" } else { "s" },
            branch.cyan(),
            other_count,
        );
        println!("  {} = ticket only on another branch, not on {}", "⬡".yellow(), branch.cyan());
    } else {
        println!(
            "  {} blocked ticket{} on {}",
            tickets.len(),
            if tickets.len() == 1 { "" } else { "s" },
            branch.cyan()
        );
    }
    Ok(())
}

// ── Helpers ──────────────────────────────────────────────────────────────────

fn resolve_milestone(
    db: &ticketry_core::Database,
    branch: &str,
    ms: Option<&str>,
) -> Result<Option<String>> {
    match ms {
        Some(ms) => match db.get_ticket(ms, branch) {
            Ok(t) if t.is_milestone => Ok(Some(t.id)),
            _ => Ok(db.resolve_milestone_slug(branch, ms)?),
        },
        None => Ok(None),
    }
}

fn parse_filters(raw: &[String]) -> Result<Vec<FieldFilter>> {
    raw.iter()
        .map(|e| FieldFilter::parse(e))
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| anyhow::anyhow!("{}", e))
}

pub fn id_cell(t: &ticketry_core::Ticket) -> String {
    if t.is_milestone {
        format!("◆ {}", t.slug)
    } else if t.parent_id.is_some() {
        format!("  └ {}", t.slug)
    } else {
        t.slug.clone()
    }
}

/// Deduplicate tickets by ID: keep the current-branch copy, collapse other-branch
/// copies into a single entry marked with the first non-current branch found.
pub fn dedup_by_branch(tickets: &mut Vec<ticketry_core::Ticket>, current_branch: &str) {
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut i = 0;
    while i < tickets.len() {
        let id = tickets[i].id.clone();
        if let Some(&prev_idx) = seen.get(&id) {
            let prev_is_current = tickets[prev_idx].branch == current_branch;
            let cur_is_current = tickets[i].branch == current_branch;
            if cur_is_current && !prev_is_current {
                tickets.remove(prev_idx);
                seen.insert(id.clone(), i - 1);
                i -= 1;
            } else {
                tickets.remove(i);
                continue;
            }
        } else {
            seen.insert(id, i);
        }
        i += 1;
    }
}

pub fn status_colored(status: &str) -> colored::ColoredString {
    match status {
        "done" => status.green(),
        "in-progress" => status.yellow(),
        "blocked" => status.red(),
        _ => status.normal(),
    }
}

/// Build a branch label for a ticket from another branch: includes author
/// and short commit hash from the most recent commit touching the ticket.
fn foreign_branch_label(repo_root: &std::path::Path, t: &ticketry_core::Ticket) -> String {
    let rel_path = t.path.strip_prefix(repo_root).ok().and_then(|p| p.to_str()).unwrap_or("?");
    let label = ticketry_core::git::last_commit_info(repo_root, &t.branch, rel_path)
        .ok()
        .flatten()
        .map(|(hash, author)| format!("{} ({}, {})", t.branch, author, hash))
        .unwrap_or_else(|| t.branch.clone());
    label
}
