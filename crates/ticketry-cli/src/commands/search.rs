use anyhow::Result;
use clap::Args;
use colored::Colorize;
use comfy_table::{presets::UTF8_BORDERS_ONLY, Cell, Color, Table};
use ticketry_core::TicketFilter;

#[derive(Args)]
pub struct SearchArgs {
    /// Search query (matched against title and description)
    pub query: String,
}

pub fn run(args: SearchArgs) -> Result<()> {
    let (_, _, db, branch) = super::open_db()?;

    let filter = TicketFilter {
        search_query: Some(args.query.clone()),
        ..Default::default()
    };

    let mut tickets = db.query_tickets(&filter)?;
    super::list::dedup_by_branch(&mut tickets, &branch);

    if tickets.is_empty() {
        println!("No tickets matching '{}'.", args.query);
        return Ok(());
    }

    let other_count = tickets.iter().filter(|t| t.branch != branch).count();

    let mut table = Table::new();
    table.load_preset(UTF8_BORDERS_ONLY);
    table.set_header(vec![
        Cell::new("ID").fg(Color::Cyan),
        Cell::new("STATUS").fg(Color::Cyan),
        Cell::new("TITLE").fg(Color::Cyan),
        Cell::new("BRANCH").fg(Color::Cyan),
    ]);
    for t in &tickets {
        let branch_cell = if t.branch == branch {
            Cell::new(&t.branch)
        } else {
            Cell::new(format!("{} ⬡", t.branch)).fg(Color::Yellow)
        };
        table.add_row(vec![
            Cell::new(super::list::id_cell(t)),
            Cell::new(super::list::status_colored(&t.status)),
            Cell::new(&t.title),
            branch_cell,
        ]);
    }

    println!("{table}");
    let on_current = tickets.len() - other_count;
    if other_count > 0 {
        println!(
            "  {} result{} for '{}' on {}, {} from other branches",
            on_current,
            if on_current == 1 { "" } else { "s" },
            args.query,
            branch.cyan(),
            other_count,
        );
    } else {
        println!(
            "  {} result{} for '{}' on {}",
            tickets.len(),
            if tickets.len() == 1 { "" } else { "s" },
            args.query,
            branch.cyan()
        );
    }
    Ok(())
}
