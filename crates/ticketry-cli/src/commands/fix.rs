use anyhow::{bail, Result};
use comfy_table::{presets::UTF8_BORDERS_ONLY, Cell, Color, Table};
use std::path::{Path, PathBuf};

use ticketry_core::{health::Severity, parser, Config};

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
    if args.staged {
        let (repo_root, config, db, branch) = super::open_db_for_staged()?;
        fix_staged_refs(&repo_root, &db, &branch)?;
        if check_staged_workflow_rules(&repo_root, &config, &branch)? {
            bail!("Workflow rule violation(s) blocked the commit.");
        }
        return Ok(());
    }

    let (repo_root, _config, db, branch) = super::open_db_quiet()?;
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
fn print_issue_table(issues: &[ticketry_core::health::HealthIssue]) {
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

    let staged = staged_markdown_files(repo_root)?;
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

/// Evaluate workflow rules against staged ticket files.
///
/// Returns `true` when any `Error`-severity violation is found (caller should
/// exit non-zero). `Warning` violations are printed but do not block.
fn check_staged_workflow_rules(
    repo_root: &Path,
    config: &Config,
    branch: &str,
) -> Result<bool> {
    if config.workflow.rules.is_empty() {
        return Ok(false);
    }

    let staged = staged_ticket_files(repo_root)?;
    if staged.is_empty() {
        return Ok(false);
    }

    let mut has_error = false;
    for file in staged {
        if let Some(blocked) = check_staged_ticket_file(repo_root, config, branch, &file)? {
            if blocked {
                has_error = true;
            }
        }
    }

    Ok(has_error)
}

fn check_staged_ticket_file(
    repo_root: &Path,
    config: &Config,
    branch: &str,
    file: &str,
) -> Result<Option<bool>> {
    let staged_content = match git_show_blob(repo_root, &format!(":{file}"))? {
        Some(content) => content,
        None => return Ok(None),
    };

    let path = PathBuf::from(file);
    let staged_ticket = parser::parse_ticket_content(&staged_content, &path, branch)?;

    let before_ticket = match git_show_blob(repo_root, &format!("HEAD:{file}"))? {
        Some(head_content) => parser::parse_ticket_content(&head_content, &path, branch)?,
        None => synthetic_before_ticket(&staged_ticket, &config.statuses.default),
    };

    let changes = super::workflow_guard::collect_changes(&before_ticket, &staged_ticket);
    if changes.is_empty() {
        return Ok(None);
    }

    let mut blocked = false;
    for change in &changes {
        if super::workflow_guard::check_violations_with_context(
            &staged_ticket,
            change,
            config,
            Some(file),
        ) {
            blocked = true;
        }
    }

    Ok(Some(blocked))
}

fn synthetic_before_ticket(staged: &ticketry_core::Ticket, default_status: &str) -> ticketry_core::Ticket {
    let mut before = staged.clone();
    before.status = default_status.to_string();
    before.assignee = None;
    before.ticket_type = None;
    before
}

fn staged_markdown_files(repo_root: &Path) -> Result<Vec<String>> {
    let output = std::process::Command::new("git")
        .args(["diff", "--cached", "--name-only", "--diff-filter=ACM"])
        .current_dir(repo_root)
        .output()?;

    if !output.status.success() {
        return Ok(Vec::new());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(stdout
        .lines()
        .filter(|line| line.ends_with(".md"))
        .map(str::to_string)
        .collect())
}

fn staged_ticket_files(repo_root: &Path) -> Result<Vec<String>> {
    Ok(staged_markdown_files(repo_root)?
        .into_iter()
        .filter(|path| is_ticket_file(path))
        .collect())
}

fn is_ticket_file(path: &str) -> bool {
    path.ends_with(".task.md") || path.ends_with(".milestone.md")
}

fn git_show_blob(repo_root: &Path, spec: &str) -> Result<Option<String>> {
    let output = std::process::Command::new("git")
        .args(["show", spec])
        .current_dir(repo_root)
        .output()?;

    if output.status.success() {
        Ok(Some(String::from_utf8_lossy(&output.stdout).to_string()))
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_ticket_file_matches_task_and_milestone_paths() {
        assert!(is_ticket_file("work/task-1.task.md"));
        assert!(is_ticket_file("work/milestone-1.milestone.md"));
        assert!(!is_ticket_file("README.md"));
        assert!(!is_ticket_file("docs/workflow-rules.md"));
    }

    #[test]
    fn synthetic_before_ticket_uses_default_status_for_new_files() {
        let staged = ticketry_core::Ticket {
            id: "id-1".to_string(),
            slug: "task-1".to_string(),
            status: "done".to_string(),
            parent_id: None,
            is_milestone: false,
            title: "T".to_string(),
            assignee: Some("alice".to_string()),
            labels: vec![],
            milestones: vec![],
            relations: std::collections::BTreeMap::new(),
            depends_on: vec![],
            priority: None,
            acceptance_criteria: vec![],
            plan: None,
            notes: vec![],
            final_summary: None,
            references: vec![],
            ticket_type: Some("task".to_string()),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            extra: Default::default(),
            path: PathBuf::from("work/task-1.task.md"),
            branch: "master".to_string(),
            description: String::new(),
        };

        let before = synthetic_before_ticket(&staged, "todo");
        assert_eq!(before.status, "todo");
        assert!(before.assignee.is_none());
        assert!(before.ticket_type.is_none());
    }
}