use anyhow::Result;
use clap::Args;
use colored::Colorize;
use comfy_table::{presets::UTF8_BORDERS_ONLY, Cell, Color, Table};
use ticketry_core::db::{FieldFilter, SortSpec};

use super::list::{id_cell, status_colored};

#[derive(Args)]
pub struct NextArgs {
    /// Filter by milestone (slug or UUID)
    #[arg(short, long)]
    pub milestone: Option<String>,

    /// Filter by any field (e.g. -f "status=todo" -f "effort<=3")
    #[arg(short = 'f', long = "filter")]
    pub filter: Vec<String>,

    /// Sort by any field (prefix with - for descending, e.g. --sort priority or --sort -effort)
    #[arg(short = 'S', long = "sort")]
    pub sort: Option<String>,

    /// Show tickets across all branches
    #[arg(long)]
    pub all_branches: bool,
}

pub fn run(args: NextArgs) -> Result<()> {
    let (_, _, db, branch) = super::open_db()?;

    let milestone_id = if let Some(ref ms) = args.milestone {
        // Try as UUID first, then as slug
        match db.get_ticket(ms, &branch) {
            Ok(t) if t.is_milestone => Some(t.id),
            _ => db.resolve_milestone_slug(&branch, ms)?,
        }
    } else {
        None
    };

    let field_filters: Vec<FieldFilter> = args.filter.iter()
        .map(|e| FieldFilter::parse(e))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| anyhow::anyhow!("{}", e))?;
    let sort_by = args.sort.as_deref().map(SortSpec::parse);

    let tickets = db.query_unblocked(&branch, args.all_branches, milestone_id.as_deref(), &field_filters, sort_by.as_ref())?;

    if tickets.is_empty() {
        let scope = if milestone_id.is_some() { " in that milestone" } else { "" };
        let branch_info = if args.all_branches { "any branch" } else { &branch };
        println!("No unblocked tickets{scope} on {}.", branch_info);
        return Ok(());
    }

    let mut table = Table::new();
    table.load_preset(UTF8_BORDERS_ONLY);
    let mut header = vec![
        Cell::new("SLUG").fg(Color::Cyan),
        Cell::new("STATUS").fg(Color::Cyan),
        Cell::new("TITLE").fg(Color::Cyan),
        Cell::new("BLOCKED BY").fg(Color::Cyan),
    ];
    if args.all_branches {
        header.push(Cell::new("BRANCH").fg(Color::Cyan));
    }
    table.set_header(header);

    for t in &tickets {
        let blocked_by = if t.depends_on.is_empty() {
            "-".to_string()
        } else {
            // All deps are done by definition of unblocked, but list them anyway
            t.depends_on.iter()
                .map(|d| format!("{} ✓", d))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut row = vec![
            Cell::new(id_cell(t)),
            Cell::new(status_colored(&t.status)),
            Cell::new(&t.title),
            Cell::new(blocked_by.dimmed()),
        ];
        if args.all_branches {
            row.push(Cell::new(&t.branch));
        }
        table.add_row(row);
    }

    println!("{table}");
    let branch_label = if args.all_branches { "all branches" } else { &branch };
    println!(
        "  {} unblocked ticket{} on {}",
        tickets.len(),
        if tickets.len() == 1 { "" } else { "s" },
        branch_label.cyan()
    );
    Ok(())
}
