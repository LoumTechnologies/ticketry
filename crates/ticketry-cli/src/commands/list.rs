use anyhow::Result;
use clap::Args;
use colored::Colorize;
use comfy_table::{presets::UTF8_BORDERS_ONLY, Cell, Color, Table};
use ticketry_core::db::{FieldFilter, SortSpec};
use ticketry_core::TicketFilter;

#[derive(Args)]
pub struct ListArgs {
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
}

pub fn run(args: ListArgs) -> Result<()> {
    let (_, _, db, branch) = super::open_db()?;

    // Resolve milestone slug to UUID if provided
    let milestone_id = if let Some(ref ms) = args.milestone {
        match db.get_ticket(ms, &branch) {
            Ok(t) if t.is_milestone => Some(t.id),
            _ => db.resolve_milestone_slug(&branch, ms)?,
        }
    } else {
        None
    };

    let is_milestone = if args.milestones_only {
        Some(true)
    } else if args.tickets_only {
        Some(false)
    } else {
        None
    };

    let field_filters: Vec<FieldFilter> = args.filter.iter()
        .map(|e| FieldFilter::parse(e))
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| anyhow::anyhow!("{}", e))?;
    let sort_by = args.sort.as_deref().map(SortSpec::parse);

    let filter = TicketFilter {
        status: args.status,
        assignee: args.assignee,
        milestone_id,
        label: args.label,
        is_milestone,
        field_filters,
        sort_by,
        ..Default::default()
    };

    let mut tickets = db.query_tickets(&filter)?;
    dedup_by_branch(&mut tickets, &branch);

    if tickets.is_empty() {
        println!("No tickets found.");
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
            Cell::new(format!("{} ⬡", t.branch)).fg(Color::Yellow)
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
                // Current branch wins — remove the previous entry.
                tickets.remove(prev_idx);
                // Re-index: the entry at prev_idx was removed, so i shifts back.
                seen.insert(id.clone(), i - 1);
                i -= 1;
            } else {
                // Keep the first entry, remove this duplicate.
                tickets.remove(i);
                continue; // don't increment i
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
