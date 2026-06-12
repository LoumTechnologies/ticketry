use anyhow::Result;
use clap::Args;
use colored::Colorize;

#[derive(Args)]
pub struct CommitsArgs {
    /// Ticket IDs or slugs to find commits for (one or more)
    pub ids: Vec<String>,

    /// Branch to look in (defaults to current branch)
    #[arg(short, long)]
    pub branch: Option<String>,

    /// Maximum number of commits to show
    #[arg(short = 'n', long)]
    pub max_count: Option<usize>,

    /// Plain text output without colour (suitable for AI/script consumption)
    #[arg(long)]
    pub plain: bool,
}

pub fn run(args: CommitsArgs) -> Result<()> {
    let (repo_root, _, db, current_branch) = super::open_db()?;
    let branch = args.branch.unwrap_or(current_branch);

    // Resolve all tickets
    let mut tickets = Vec::new();
    let mut all_descendants: std::collections::HashSet<String> = std::collections::HashSet::new();
    for id in &args.ids {
        let ticket = super::status::resolve_ticket(&db, &repo_root, id, &branch)?;
        let descendants = db.get_descendant_ids(&ticket.id, &branch)?;
        all_descendants.extend(descendants);
        tickets.push(ticket);
    }

    let ticket_ids: Vec<&str> = tickets.iter().map(|t| t.id.as_str()).collect();

    let commits_with_gaps = ticketry_core::find_ticket_commits_with_gaps(
        &db,
        &repo_root,
        &ticket_ids,
        &branch,
        args.max_count,
    )?;

    if args.plain {
        println!("ticket_count: {}", tickets.len());
        for t in &tickets {
            println!("ticket: {} {} {}", t.id, t.slug, t.title);
        }
        if !all_descendants.is_empty() {
            println!("descendant_count: {}", all_descendants.len());
        }
        let match_count = commits_with_gaps.iter().filter(|(_, m)| *m).count();
        println!("commit_count: {}", match_count);
        for (c, is_match) in &commits_with_gaps {
            if *is_match {
                println!(
                    "{} {} {} {}",
                    c.short_hash, c.author, c.date, c.subject
                );
            }
        }
        return Ok(());
    }

    // ── Coloured, graph-like output ─────────────────────────────────────
    let sep = "─".repeat(60);

    // Header
    println!("{}", sep.dimmed());
    if tickets.len() == 1 {
        let t = &tickets[0];
        print!("  {} {}",
            "Commits for".bold(),
            format!("{} ({})", t.slug.cyan().bold(), t.title).bold()
        );
    } else {
        print!("  {} {} tickets",
            "Commits for".bold(),
            tickets.len().to_string().bold()
        );
    }
    if !all_descendants.is_empty() {
        let mut desc_slugs: Vec<String> = Vec::new();
        for id in &all_descendants {
            if let Ok(t) = db.get_ticket(id, &branch) {
                desc_slugs.push(t.slug);
            }
        }
        desc_slugs.sort();
        println!();
        println!(
            "  {} {}",
            "Including descendants:".dimmed(),
            desc_slugs.join(", ")
        );
    } else {
        println!();
    }
    println!("{}", sep.dimmed());

    // Walk commits in chronological order (git log returns newest first,
    // but graph display is more intuitive newest-first, so reverse).
    // Actually, `git log --graph --oneline` shows newest first, so keep this order.
    let match_count = commits_with_gaps.iter().filter(|(_, m)| *m).count();

    if match_count == 0 {
        println!("  No commits found matching this ticket or its descendants.");
        return Ok(());
    }

    // Build the set of all known slugs for multi-match detection
    let all_slugs = collect_all_slugs(&tickets, &all_descendants, &db, &branch);

    let mut gap = false;
    let mut seen_first_match = false;
    for (c, is_match) in &commits_with_gaps {
        if *is_match {
            seen_first_match = true;
            // Print the commit line in --oneline style
            print!("  {}", "*".yellow());
            print!(" {}", c.short_hash.yellow().bold());
            if !c.refs.is_empty() {
                // Decorate with refs like git does
                let refs_display = decorate_refs(&c.refs);
                print!(" ({})", refs_display);
            }
            println!(" {}", c.subject);

            // Only show sub-line when 0 or 2+ distinct slugs appear
            let matched = distinct_slugs_in_subject(&c.subject, &all_slugs);
            if matched.len() != 1 {
                let label = if matched.is_empty() {
                    "(via UUID or child)".to_string()
                } else {
                    matched.join(", ")
                };
                println!(
                    "      {} {}  {} {}",
                    "├─ matched:".dimmed(),
                    label.dimmed(),
                    c.author.dimmed(),
                    format_date(&c.date).dimmed()
                );
            }
            gap = false;
        } else if seen_first_match && !gap {
            // First non-matching commit after a match: print ellipsis
            println!(
                "  {}",
                "...".dimmed()
            );
            gap = true;
        }
    }

    println!("{}", sep.dimmed());
    println!("  {} matching commit(s).", match_count);

    Ok(())
}

/// Format refs like git's `--decorate`: color HEAD/branches specially.
fn decorate_refs(refs: &str) -> String {
    if refs.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = refs
        .split(", ")
        .map(|r| {
            if r.starts_with("HEAD -> ") {
                format!("{} -> {}", "HEAD".cyan().bold(), r.strip_prefix("HEAD -> ").unwrap_or("").green().bold())
            } else if r.starts_with("tag: ") {
                format!("{}: {}", "tag".yellow(), r.strip_prefix("tag: ").unwrap_or("").yellow())
            } else {
                r.green().bold().to_string()
            }
        })
        .collect();
    parts.join(", ")
}

/// Collect all slugs from tickets and their descendants.
fn collect_all_slugs(
    tickets: &[ticketry_core::Ticket],
    descendants: &std::collections::HashSet<String>,
    db: &ticketry_core::Database,
    branch: &str,
) -> Vec<String> {
    let mut slugs: Vec<String> = tickets.iter().map(|t| t.slug.clone()).collect();
    for id in descendants {
        if let Ok(t) = db.get_ticket(id, branch) {
            slugs.push(t.slug);
        }
    }
    slugs.sort();
    slugs.dedup();
    slugs
}

/// Return distinct slugs that appear (case-insensitively) in the subject line.
fn distinct_slugs_in_subject(subject: &str, all_slugs: &[String]) -> Vec<String> {
    let subject_lower = subject.to_lowercase();
    let mut found: Vec<String> = all_slugs
        .iter()
        .filter(|s| subject_lower.contains(&s.to_lowercase()))
        .cloned()
        .collect();
    found.sort();
    found
}

/// Format an ISO 8601 date string to a shorter display form.
fn format_date(iso: &str) -> String {
    if let Some(idx) = iso.find('+').or_else(|| iso.rfind('-').filter(|&i| i > 19)) {
        iso[..idx].replace('T', " ")
    } else if iso.len() > 16 {
        iso[..16].replace('T', " ")
    } else {
        iso.replace('T', " ")
    }
}
