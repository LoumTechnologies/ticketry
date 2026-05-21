use anyhow::Result;
use clap::Args;
use colored::Colorize;
use comfy_table::{presets::UTF8_BORDERS_ONLY, Cell, Color, Table};
use ticketry_core::TicketFilter;

#[derive(Args)]
pub struct SearchArgs {
    /// Search query (matched against title and description)
    pub query: String,

    /// Search across all branches
    #[arg(long)]
    pub all_branches: bool,
}

pub fn run(args: SearchArgs) -> Result<()> {
    let (_, _, db, branch) = super::open_db()?;

    let filter = TicketFilter {
        branch: Some(branch.clone()),
        all_branches: args.all_branches,
        search_query: Some(args.query.clone()),
        ..Default::default()
    };

    let tickets = db.query_tickets(&filter)?;

    if tickets.is_empty() {
        println!("No tickets matching '{}'.", args.query);
        return Ok(());
    }

    let mut table = Table::new();
    table.load_preset(UTF8_BORDERS_ONLY);

    if args.all_branches {
        table.set_header(vec![
            Cell::new("BRANCH").fg(Color::Cyan),
            Cell::new("ID").fg(Color::Cyan),
            Cell::new("STATUS").fg(Color::Cyan),
            Cell::new("TITLE").fg(Color::Cyan),
        ]);
        for t in &tickets {
            table.add_row(vec![
                Cell::new(&t.branch),
                Cell::new(super::list::id_cell(t)),
                Cell::new(super::list::status_colored(&t.status)),
                Cell::new(&t.title),
            ]);
        }
    } else {
        table.set_header(vec![
            Cell::new("ID").fg(Color::Cyan),
            Cell::new("STATUS").fg(Color::Cyan),
            Cell::new("TITLE").fg(Color::Cyan),
        ]);
        for t in &tickets {
            table.add_row(vec![
                Cell::new(super::list::id_cell(t)),
                Cell::new(super::list::status_colored(&t.status)),
                Cell::new(&t.title),
            ]);
        }
    }

    println!("{table}");
    println!(
        "  {} result{} for '{}' on branch {}",
        tickets.len(),
        if tickets.len() == 1 { "" } else { "s" },
        args.query,
        branch.cyan()
    );
    Ok(())
}
