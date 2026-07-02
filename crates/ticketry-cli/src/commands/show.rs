use anyhow::Result;
use clap::Args;
use colored::Colorize;
use ticketry_core::{relative, resolve_transclusions, TicketFilter};

#[derive(Args)]
pub struct ShowArgs {
    /// Ticket ID to show
    pub id: String,

    /// Branch to look in (defaults to current branch)
    #[arg(short, long)]
    pub branch: Option<String>,

    /// Plain text output without colour (suitable for AI/script consumption)
    #[arg(long)]
    pub plain: bool,

    /// Emit the full ticket record as a JSON object on stdout. Takes precedence
    /// over --plain.
    #[arg(long)]
    pub json: bool,
}

pub fn run(args: ShowArgs) -> Result<()> {
    let (repo_root, _, db, current_branch) = super::open_db()?;

    let branch = args.branch.unwrap_or(current_branch);

    let ticket = super::status::resolve_ticket(&db, &repo_root, &args.id, &branch)?;

    // Fetch children
    let children = db.query_tickets(&TicketFilter {
        branch: Some(branch.clone()),
        parent_id: Some(ticket.id.clone()),
        ..Default::default()
    })?;

    // Warn if this ticket (or an ancestor) is in a circular dependency.
    let cycle_ids = db.find_cycle_ids_and_affected(&branch)?;

    if args.json {
        // Full ticket record as a JSON object. `path`/`full_path` follow the
        // MCP shape (repo-relative / absolute). Children and a circular-dep
        // warning are attached for parity with the human-readable views.
        let mut v = super::ticket_json(&ticket, &repo_root);
        if let Some(obj) = v.as_object_mut() {
            let child_ids: Vec<&str> = children.iter().map(|c| c.id.as_str()).collect();
            obj.insert("children".to_string(), serde_json::json!(child_ids));
            if cycle_ids.contains(&ticket.id) {
                obj.insert(
                    "_warning".to_string(),
                    serde_json::json!("circular dependency detected"),
                );
            }
        }
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }

    if args.plain {
        // Plain text — no ANSI, structured for AI consumption.
        println!("id: {}", ticket.id);
        println!("slug: {}", ticket.slug);
        println!("title: {}", ticket.title);
        if ticket.is_milestone {
            println!("type: milestone");
        }
        println!("status: {}", ticket.status);
        println!("branch: {branch}");
        if let Some(ref p) = ticket.parent_id {
            println!("parent: {p}");
        }
        if let Some(ref a) = ticket.assignee {
            println!("assignee: {a}");
        }
        if let Some(ref p) = ticket.priority {
            println!("priority: {p}");
        }
        if !ticket.labels.is_empty() {
            println!("labels: {}", ticket.labels.join(", "));
        }
        if !ticket.milestones.is_empty() {
            println!("milestones: {}", ticket.milestones.join(", "));
        }
        if !ticket.depends_on.is_empty() {
            println!("depends_on: {}", ticket.depends_on.join(", "));
        }
        if !children.is_empty() {
            let ids: Vec<_> = children.iter().map(|c| c.id.as_str()).collect();
            println!("children: {}", ids.join(", "));
        }
        println!(
            "created_at: {}",
            ticket.created_at.format("%Y-%m-%dT%H:%M:%SZ")
        );
        println!(
            "updated_at: {}",
            ticket.updated_at.format("%Y-%m-%dT%H:%M:%SZ")
        );
        println!("path: {}", relative(&repo_root, &ticket.path));
        println!("file: {}", ticket.path.display());

        if !ticket.acceptance_criteria.is_empty() {
            println!("acceptance_criteria:");
            for (i, ac) in ticket.acceptance_criteria.iter().enumerate() {
                let mark = if ac.done { "x" } else { " " };
                println!("  {}. [{}] {}", i + 1, mark, ac.text);
            }
        }
        if let Some(ref plan) = ticket.plan {
            println!("plan:");
            for line in plan.lines() {
                println!("  {line}");
            }
        }
        if !ticket.notes.is_empty() {
            println!("notes:");
            for (i, note) in ticket.notes.iter().enumerate() {
                println!("  {}. {note}", i + 1);
            }
        }
        if let Some(ref summary) = ticket.final_summary {
            println!("final_summary:");
            for line in summary.lines() {
                println!("  {line}");
            }
        }
        if !ticket.references.is_empty() {
            println!("references:");
            for (i, r) in ticket.references.iter().enumerate() {
                println!("  {}. {r}", i + 1);
            }
        }
        if !ticket.description.is_empty() {
            let description = resolve_transclusions(&ticket.description, &repo_root);
            println!("description:");
            for line in description.lines() {
                println!("  {line}");
            }
        }
        if cycle_ids.contains(&ticket.id) {
            println!("warning: circular dependency detected");
        }
        return Ok(());
    }

    // Coloured display.
    let sep = "─".repeat(60);
    println!("{}", sep.dimmed());
    if ticket.is_milestone {
        println!(
            "  {} {}",
            "◆ MILESTONE".bold().magenta(),
            ticket.slug.cyan()
        );
    } else {
        print!("  {} {}", ticket.slug.cyan().bold(), ticket.title.bold());
        if let Some(ref parent) = ticket.parent_id {
            print!("  (child of {})", parent.cyan());
        }
        println!();
    }
    println!("{}", sep.dimmed());

    let row = |label: &str, value: &str| {
        println!("  {:14} {}", format!("{label}:").dimmed(), value);
    };

    row("Status", &status_colored(&ticket.status).to_string());
    row("UUID", &ticket.id);
    row("Branch", &branch);

    if let Some(ref assignee) = ticket.assignee {
        row("Assignee", assignee);
    }
    if let Some(ref priority) = ticket.priority {
        row("Priority", &priority.to_string());
    }
    if !ticket.labels.is_empty() {
        row("Labels", &ticket.labels.join(", "));
    }
    if !ticket.milestones.is_empty() {
        row("Milestones", &ticket.milestones.join(", "));
    }
    if !ticket.depends_on.is_empty() {
        row("Depends on", &ticket.depends_on.join(", "));
    }
    if !children.is_empty() {
        let child_ids: Vec<_> = children.iter().map(|c| c.id.as_str()).collect();
        row("Children", &child_ids.join(", "));
    }

    if cycle_ids.contains(&ticket.id) {
        println!();
        println!(
            "  {} Circular dependency detected — this ticket or one of its ancestors",
            "WARNING:".red().bold()
        );
        println!("             is involved in a dependency cycle.");
    }
    row(
        "Created",
        &ticket.created_at.format("%Y-%m-%d %H:%M UTC").to_string(),
    );
    row(
        "Updated",
        &ticket.updated_at.format("%Y-%m-%d %H:%M UTC").to_string(),
    );
    row("File", &ticket.path.display().to_string());

    if !ticket.acceptance_criteria.is_empty() {
        println!("{}", sep.dimmed());
        println!("  {}", "Acceptance Criteria".bold());
        for (i, ac) in ticket.acceptance_criteria.iter().enumerate() {
            let mark = if ac.done {
                "[x]".green()
            } else {
                "[ ]".dimmed()
            };
            println!("  {} {}. {}", mark, i + 1, ac.text);
        }
    }

    if let Some(ref plan) = ticket.plan {
        println!("{}", sep.dimmed());
        println!("  {}", "Plan".bold());
        for line in plan.lines() {
            println!("  {line}");
        }
    }

    if !ticket.notes.is_empty() {
        println!("{}", sep.dimmed());
        println!("  {}", "Notes".bold());
        for (i, note) in ticket.notes.iter().enumerate() {
            println!("  {}. {note}", i + 1);
        }
    }

    if let Some(ref summary) = ticket.final_summary {
        println!("{}", sep.dimmed());
        println!("  {}", "Final Summary".bold());
        for line in summary.lines() {
            println!("  {line}");
        }
    }

    if !ticket.references.is_empty() {
        println!("{}", sep.dimmed());
        println!("  {}", "References".bold());
        for (i, r) in ticket.references.iter().enumerate() {
            println!("  {}. {r}", i + 1);
        }
    }

    if !ticket.description.is_empty() {
        println!("{}", sep.dimmed());
        println!("{}", resolve_transclusions(&ticket.description, &repo_root));
    }
    println!("{}", sep.dimmed());

    Ok(())
}

fn status_colored(status: &str) -> colored::ColoredString {
    match status {
        "done" => status.green(),
        "in-progress" => status.yellow(),
        "blocked" => status.red(),
        _ => status.normal(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_colored_embeds_status_text() {
        assert!(status_colored("done").to_string().contains("done"));
        assert!(status_colored("in-progress")
            .to_string()
            .contains("in-progress"));
        assert!(status_colored("blocked").to_string().contains("blocked"));
        assert_eq!(status_colored("todo").to_string(), "todo");
    }
}
