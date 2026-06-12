use anyhow::Result;
use clap::Args;
use colored::Colorize;
use comfy_table::{presets::UTF8_BORDERS_ONLY, Cell, Color, Table};
use ticketry_core::db::{FieldFilter, SortSpec};

use super::list::{dedup_by_branch, id_cell, status_colored};

#[derive(Args)]
pub struct BlockedArgs {
    /// Filter by milestone (slug or UUID)
    #[arg(short, long)]
    pub milestone: Option<String>,

    /// Filter by any field (e.g. -f "status=todo" -f "effort<=3")
    #[arg(short = 'f', long = "filter")]
    pub filter: Vec<String>,

    /// Sort by any field (prefix with - for descending, e.g. --sort priority or --sort -effort)
    #[arg(short = 'S', long = "sort")]
    pub sort: Option<String>,
}

pub fn run(args: BlockedArgs) -> Result<()> {
    let (_, _, db, branch) = super::open_db()?;

    let milestone_id = if let Some(ref ms) = args.milestone {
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

    let mut tickets = db.query_blocked(milestone_id.as_deref(), &field_filters, sort_by.as_ref())?;
    dedup_by_branch(&mut tickets, &branch);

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
                .map(|d| d.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let waiting_display = if waiting_on.is_empty() { "-".to_string() } else { waiting_on };
        let branch_cell = if t.branch == branch {
            Cell::new(&t.branch)
        } else {
            Cell::new(format!("{} ⬡", t.branch)).fg(Color::Yellow)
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
