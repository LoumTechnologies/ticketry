use anyhow::Result;
use comfy_table::{presets::UTF8_BORDERS_ONLY, Cell, Color, Table};
use std::path::Path;

use ticketry_core::health::{HealthIssue, Severity};

#[derive(clap::Args, Debug)]
pub struct FixArgs {
    /// Show the full detail for each issue (e.g. affected tickets/branches).
    #[arg(short, long)]
    pub details: bool,

    /// Only fix reference issues in currently staged files (for pre-commit hook use).
    /// Skips the health-check table and only normalizes ticket references.
    #[arg(long, conflicts_with = "details")]
    pub staged: bool,
}

pub fn run(args: FixArgs) -> Result<()> {
    let (repo_root, _config, db, branch) = super::open_db_quiet()?;

    if args.staged {
        return fix_staged_refs(&repo_root, &db, &branch);
    }
    let issues = ticketry_core::health::run_checks(&db, &repo_root, &branch);

    if issues.is_empty() {
        println!("✓ No issues found.");
        return Ok(());
    }

    print_issue_table(&issues);

    // Optionally show the full detail for each issue.
    if args.details {
        println!();
        for issue in &issues {
            println!("[{}] {}", issue.code, issue.title);
            for line in issue.detail.lines() {
                println!("    {line}");
            }
            println!();
        }
    }

    let fixable_count = issues.iter().filter(|i| i.fixable).count();
    let manual_count = issues.len() - fixable_count;

    // Apply fixes for fixable issues.
    if fixable_count > 0 {
        println!("\nFixing {fixable_count} issue(s)…");
        let fixed = ticketry_core::health::run_fixes(&db, &repo_root, &branch)?;
        for msg in &fixed {
            println!("  ✓ {msg}");
        }

        let remaining_fixable = ticketry_core::health::run_checks(&db, &repo_root, &branch)
            .iter()
            .filter(|i| i.fixable)
            .count();
        if remaining_fixable > 0 {
            println!("  ⚠ {remaining_fixable} fixable issue(s) could not be resolved.");
        }
    }

    // Manual issues only need a one-line nudge.
    if manual_count > 0 {
        let hint = if args.details {
            ""
        } else {
            " (run with --details)"
        };
        println!("\n{manual_count} issue(s) require manual resolution{hint}.");
    }

    Ok(())
}

/// Render all issues as a single compact table: one row per issue.
fn print_issue_table(issues: &[HealthIssue]) {
    let mut table = Table::new();
    table.load_preset(UTF8_BORDERS_ONLY);
    table.set_header(vec![
        Cell::new("SEVERITY").fg(Color::Cyan),
        Cell::new("CODE").fg(Color::Cyan),
        Cell::new("ISSUE").fg(Color::Cyan),
        Cell::new("FIX").fg(Color::Cyan),
    ]);

    for issue in issues {
        let (sev_label, sev_color) = match issue.severity {
            Severity::Error => ("error", Color::Red),
            Severity::Warning => ("warning", Color::Yellow),
            Severity::Info => ("info", Color::Blue),
        };
        let (fix_label, fix_color) = if issue.fixable {
            ("auto", Color::Green)
        } else {
            ("manual", Color::DarkGrey)
        };

        table.add_row(vec![
            Cell::new(sev_label).fg(sev_color),
            Cell::new(issue.code),
            Cell::new(&issue.title),
            Cell::new(fix_label).fg(fix_color),
        ]);
    }

    println!("{table}");
}

/// Normalize ticket references in staged markdown files only.
/// Called from the pre-commit hook via `ticketry fix --staged`.
fn fix_staged_refs(repo_root: &Path, db: &ticketry_core::Database, branch: &str) -> Result<()> {
    let index = ticketry_core::reference::TicketIndex::from_db(db, repo_root, branch)?;

    if index.slug_to_path.is_empty() && index.id_to_path.is_empty() {
        return Ok(());
    }

    // Get list of staged files from git
    let output = std::process::Command::new("git")
        .args(["diff", "--cached", "--name-only", "--diff-filter=ACM"])
        .current_dir(repo_root)
        .output()?;

    if !output.status.success() {
        return Ok(());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let staged: Vec<&str> = stdout.lines().filter(|l| l.ends_with(".md")).collect();

    if staged.is_empty() {
        return Ok(());
    }

    for file in &staged {
        let abs_path = repo_root.join(file);
        let content = match std::fs::read_to_string(&abs_path) {
            Ok(c) => c,
            Err(_) => continue,
        };
        let rel_path = Path::new(file);
        let result = ticketry_core::reference::normalize_file(&content, &index, rel_path);

        if result.is_modified() {
            std::fs::write(&abs_path, &result.content)?;
            // Re-stage so the fixed version is committed
            std::process::Command::new("git")
                .args(["add", file])
                .current_dir(repo_root)
                .status()?;
        }
    }

    Ok(())
}
