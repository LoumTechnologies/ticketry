use anyhow::Result;
use clap::Args;
use colored::Colorize;
use comfy_table::{presets::UTF8_BORDERS_ONLY, Cell, Color, Table};

use super::list::{id_cell, status_colored};

#[derive(Args)]
pub struct NextArgs {
    /// Filter by milestone (slug or UUID)
    #[arg(short, long)]
    pub milestone: Option<String>,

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

    let tickets = db.query_unblocked(&branch, milestone_id.as_deref())?;

    if tickets.is_empty() {
        let scope = if milestone_id.is_some() { " in that milestone" } else { "" };
        println!("No unblocked tickets{scope} on branch {}.", branch);
        return Ok(());
    }

    let mut table = Table::new();
    table.load_preset(UTF8_BORDERS_ONLY);
    table.set_header(vec![
        Cell::new("SLUG").fg(Color::Cyan),
        Cell::new("STATUS").fg(Color::Cyan),
        Cell::new("TITLE").fg(Color::Cyan),
        Cell::new("BLOCKED BY").fg(Color::Cyan),
    ]);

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
        table.add_row(vec![
            Cell::new(id_cell(t)),
            Cell::new(status_colored(&t.status)),
            Cell::new(&t.title),
            Cell::new(blocked_by.dimmed()),
        ]);
    }

    println!("{table}");
    println!(
        "  {} unblocked ticket{} on branch {}",
        tickets.len(),
        if tickets.len() == 1 { "" } else { "s" },
        branch.cyan()
    );
    Ok(())
}
