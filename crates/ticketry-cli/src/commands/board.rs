use anyhow::Result;
use clap::Args;
use colored::Colorize;
use comfy_table::{presets::UTF8_FULL, Cell, Color, Table};
use std::collections::HashMap;
use ticketry_core::{Ticket, TicketFilter};

const CARD_WIDTH: usize = 24;

#[derive(Args)]
pub struct BoardArgs {
    /// Filter by milestone ID
    #[arg(short, long)]
    pub milestone: Option<String>,

    /// Include tickets with 'archived' status
    #[arg(long)]
    pub include_archived: bool,

    /// Export board to a markdown file
    #[arg(long, value_name = "FILE")]
    pub export: Option<String>,
}

pub fn run(args: BoardArgs) -> Result<()> {
    let (_, config, db, branch) = super::open_db()?;

    let filter = TicketFilter {
        branch: Some(branch.clone()),
        milestone_id: args.milestone.clone(),
        is_milestone: Some(false),
        ..Default::default()
    };
    let all_tickets = db.query_tickets(&filter)?;

    let board_statuses: Vec<&str> = config
        .statuses
        .list
        .iter()
        .filter(|s| args.include_archived || s.as_str() != "archived")
        .map(|s| s.as_str())
        .collect();

    let mut by_status: HashMap<&str, Vec<&Ticket>> = board_statuses
        .iter()
        .map(|&s| (s, vec![]))
        .collect();

    for t in &all_tickets {
        if let Some(col) = by_status.get_mut(t.status.as_str()) {
            col.push(t);
        }
    }

    if let Some(ref path) = args.export {
        export_markdown(&board_statuses, &by_status, path)?;
        println!("Board exported to {path}");
        return Ok(());
    }

    render_terminal(&board_statuses, &by_status, &branch);
    Ok(())
}

fn render_terminal(
    statuses: &[&str],
    by_status: &HashMap<&str, Vec<&Ticket>>,
    branch: &str,
) {
    let mut table = Table::new();
    table.load_preset(UTF8_FULL);

    table.set_header(
        statuses
            .iter()
            .map(|s| Cell::new(s.to_uppercase()).fg(status_color(s))),
    );

    let max_rows = statuses
        .iter()
        .map(|s| by_status[s].len())
        .max()
        .unwrap_or(0);

    if max_rows == 0 {
        println!("No tickets on board.");
        return;
    }

    for i in 0..max_rows {
        let row: Vec<Cell> = statuses
            .iter()
            .map(|s| {
                let col = &by_status[s];
                if i < col.len() {
                    let t = col[i];
                    Cell::new(format!("{}\n{}", t.id, truncate(&t.title, CARD_WIDTH)))
                } else {
                    Cell::new("")
                }
            })
            .collect();
        table.add_row(row);
    }

    println!("{table}");
    println!("  Branch: {}", branch.cyan());
}

fn export_markdown(
    statuses: &[&str],
    by_status: &HashMap<&str, Vec<&Ticket>>,
    path: &str,
) -> Result<()> {
    let mut out = String::new();
    out.push_str("# Board\n\n");

    for &status in statuses {
        out.push_str(&format!("## {}\n\n", capitalize(status)));
        let tickets = &by_status[status];
        if tickets.is_empty() {
            out.push_str("*(empty)*\n");
        } else {
            for t in tickets.iter() {
                let priority = t
                    .priority
                    .as_ref()
                    .map(|p| format!(" `{p}`"))
                    .unwrap_or_default();
                out.push_str(&format!("- **{}**: {}{}\n", t.id, t.title, priority));
            }
        }
        out.push('\n');
    }

    std::fs::write(path, out)?;
    Ok(())
}

fn truncate(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        s.to_string()
    } else {
        chars[..max - 1].iter().collect::<String>() + "…"
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
    }
}

fn status_color(status: &str) -> Color {
    match status {
        "done" => Color::Green,
        "in-progress" => Color::Yellow,
        "blocked" => Color::Red,
        "archived" => Color::DarkGrey,
        _ => Color::Cyan,
    }
}
