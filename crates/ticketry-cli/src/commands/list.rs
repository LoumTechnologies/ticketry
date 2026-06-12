use anyhow::Result;
use clap::Args;
use colored::Colorize;
use comfy_table::{presets::UTF8_BORDERS_ONLY, Cell, Color, Table};
use ticketry_core::db::{ExtraFilter, SortSpec};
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

    /// Filter by extra YAML fields (e.g. -e "effort<=3" -e "priority=p0")
    #[arg(short = 'e', long = "extra")]
    pub extra: Vec<String>,

    /// Sort by an extra YAML field (prefix with - for descending, e.g. --sort priority or --sort -effort)
    #[arg(short = 'S', long = "sort")]
    pub sort: Option<String>,

    /// Show only milestones
    #[arg(long)]
    pub milestones_only: bool,

    /// Show only tickets (not milestones)
    #[arg(long)]
    pub tickets_only: bool,

    /// Show tickets across all branches
    #[arg(long)]
    pub all_branches: bool,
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

    let extra_filters: Vec<ExtraFilter> = args.extra.iter()
        .map(|e| ExtraFilter::parse(e))
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| anyhow::anyhow!("{}", e))?;
    let sort_extra = args.sort.as_deref().map(SortSpec::parse);

    let filter = TicketFilter {
        branch: Some(branch.clone()),
        all_branches: args.all_branches,
        status: args.status,
        assignee: args.assignee,
        milestone_id,
        label: args.label,
        is_milestone,
        extra_filters,
        sort_extra,
        ..Default::default()
    };

    let tickets = db.query_tickets(&filter)?;

    if tickets.is_empty() {
        println!("No tickets found.");
        return Ok(());
    }

    let mut table = Table::new();
    table.load_preset(UTF8_BORDERS_ONLY);
    table.set_header(vec![
        Cell::new("SLUG").fg(Color::Cyan),
        Cell::new("STATUS").fg(Color::Cyan),
        Cell::new("TITLE").fg(Color::Cyan),
        Cell::new("ASSIGNEE").fg(Color::Cyan),
        Cell::new("PRIORITY").fg(Color::Cyan),
    ]);

    if args.all_branches {
        table.set_header(vec![
            Cell::new("BRANCH").fg(Color::Cyan),
            Cell::new("SLUG").fg(Color::Cyan),
            Cell::new("ID").fg(Color::Cyan),
            Cell::new("STATUS").fg(Color::Cyan),
            Cell::new("TITLE").fg(Color::Cyan),
            Cell::new("ASSIGNEE").fg(Color::Cyan),
            Cell::new("PRIORITY").fg(Color::Cyan),
        ]);
        for t in &tickets {
            let priority = t
                .priority
                .as_ref()
                .map(|p| p.to_string())
                .unwrap_or_else(|| "-".into());
            table.add_row(vec![
                Cell::new(&t.branch),
                Cell::new(id_cell(t)),
                Cell::new(&t.id),
                Cell::new(status_colored(&t.status)),
                Cell::new(&t.title),
                Cell::new(t.assignee.as_deref().unwrap_or("-")),
                Cell::new(priority),
            ]);
        }
    } else {
        for t in &tickets {
            let priority = t
                .priority
                .as_ref()
                .map(|p| p.to_string())
                .unwrap_or_else(|| "-".into());
            table.add_row(vec![
                Cell::new(id_cell(t)),
                Cell::new(status_colored(&t.status)),
                Cell::new(&t.title),
                Cell::new(t.assignee.as_deref().unwrap_or("-")),
                Cell::new(priority),
            ]);
        }
    }

    println!("{table}");
    println!(
        "  {} ticket{} on branch {}",
        tickets.len(),
        if tickets.len() == 1 { "" } else { "s" },
        branch.cyan()
    );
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

pub fn status_colored(status: &str) -> colored::ColoredString {
    match status {
        "done" => status.green(),
        "in-progress" => status.yellow(),
        "blocked" => status.red(),
        _ => status.normal(),
    }
}
