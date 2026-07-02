use anyhow::{Context, Result};
use clap::Args;
use colored::Colorize;
use std::path::PathBuf;
use ticketry_core::parser;

#[derive(Args)]
pub struct EditArgs {
    /// Ticket ID to edit
    pub id: String,

    /// Replace the ticket body with this inline text (non-interactive).
    /// Skips $EDITOR. Mutually exclusive with --body-file.
    #[arg(long, conflicts_with = "body_file")]
    pub body: Option<String>,

    /// Replace the ticket body from a file (non-interactive); the special value
    /// `-` reads from STDIN. Skips $EDITOR. Mutually exclusive with --body.
    #[arg(long)]
    pub body_file: Option<PathBuf>,

    /// Replace the ticket title non-interactively.
    #[arg(long)]
    pub title: Option<String>,

    /// Emit machine-readable JSON describing the updated ticket.
    #[arg(long)]
    pub json: bool,
}

pub fn run(args: EditArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;
    let display_id = args.id.clone();

    // Resolve by UUID *or* slug (with cross-branch import fallback), matching
    // `show`/`status`. `get_ticket_or_import` alone only resolves UUIDs, so a
    // slug like `task-1` would not be found.
    let ticket = super::status::resolve_ticket(&db, &repo_root, &args.id, &branch)
        .map_err(|_| anyhow::anyhow!("Ticket '{}' not found on branch '{}'", args.id, branch))?;

    let path = ticket.path.clone();

    // task-125: non-interactive body replacement. When --body / --body-file is
    // supplied, replace the body, bump updated_at, write, run pre-write guards,
    // and reindex atomically — no $EDITOR, no manual `ticketry index`.
    if args.body.is_some() || args.body_file.is_some() || args.title.is_some() {
        // --body / --body-file are mutually exclusive (clap `conflicts_with`).
        // `--body-file -` reads the whole of STDIN, mirroring `new` (task-120).
        let new_body: Option<String> = match (&args.body, &args.body_file) {
            (Some(text), _) => Some(text.clone()),
            (None, Some(file)) => {
                if file.as_os_str() == "-" {
                    let mut buf = String::new();
                    std::io::Read::read_to_string(&mut std::io::stdin(), &mut buf)
                        .context("failed to read body from stdin")?;
                    Some(buf)
                } else {
                    Some(std::fs::read_to_string(file).with_context(|| {
                        format!("failed to read --body-file '{}'", file.display())
                    })?)
                }
            }
            (None, None) => None,
        };

        let title_changed = args
            .title
            .as_deref()
            .is_some_and(|title| title != ticket.title);
        let body_changed = new_body
            .as_deref()
            .is_some_and(|body| body != ticket.description);

        if !title_changed && !body_changed {
            print_edit_result(&ticket, &repo_root, args.json, &display_id)?;
            return Ok(());
        };

        // Preserve the original on-disk content so we can restore it if a
        // pre-write guard rejects the change.
        let original_content = std::fs::read_to_string(&path)?;

        let mut updated = ticket.clone();
        if let Some(title) = args.title {
            updated.title = title;
        }
        if let Some(body) = new_body {
            updated.description = body;
        }
        updated.updated_at = chrono::Utc::now();

        let rendered = parser::render_ticket(&updated)?;
        std::fs::write(&path, &rendered)?;

        // Re-parse from disk so guards evaluate exactly what was written.
        let parsed = parser::parse_ticket_file(&path, &branch)?;

        let mut has_error = false;
        // task-92: field schema guard
        if super::workflow_guard::check_field_schema_violations(&parsed, &config) {
            has_error = true;
        }
        // task-99: body heading rule guard
        if super::workflow_guard::check_body_rule_violations(&parsed, &config) {
            has_error = true;
        }

        if has_error {
            // Restore the pre-edit file; do not commit bad state.
            std::fs::write(&path, original_content)?;
            anyhow::bail!("Body update rejected due to rule violation(s).");
        }

        db.upsert_ticket(&parsed)?;
        print_edit_result(&parsed, &repo_root, args.json, &display_id)?;
        return Ok(());
    }

    loop {
        super::new::open_in_editor(&path)?;

        let updated = parser::parse_ticket_file(&path, &branch)?;

        // Build proposed changes and evaluate rules.
        // Priority: status transition takes precedence; field changes are secondary.
        let changes = super::workflow_guard::collect_changes(&ticket, &updated);
        let mut has_error = false;
        for change in &changes {
            if super::workflow_guard::check_violations(&ticket, change, &config) {
                has_error = true;
            }
        }
        // task-92: field schema guard
        if super::workflow_guard::check_field_schema_violations(&updated, &config) {
            has_error = true;
        }
        // task-99: body heading rule guard
        if super::workflow_guard::check_body_rule_violations(&updated, &config) {
            has_error = true;
        }
        // task-93: hierarchy enforcement — validate allowed_children when parent_id changes
        if updated.parent_id != ticket.parent_id {
            if let Some(ref pid) = updated.parent_id {
                match db.get_ticket(pid, &branch) {
                    Ok(parent_ticket) => {
                        if super::workflow_guard::check_hierarchy_violation(
                            parent_ticket.ticket_type.as_deref(),
                            updated.ticket_type.as_deref(),
                            &config,
                        ) {
                            has_error = true;
                        }
                    }
                    Err(_) => {
                        eprintln!(
                            "error[HIERARCHY]: parent ticket '{}' not found on branch '{}'",
                            pid, branch
                        );
                        has_error = true;
                    }
                }
            }
        }

        if !has_error {
            // All clear — write through.
            db.upsert_ticket(&updated)?;
            print_edit_result(&updated, &repo_root, args.json, &display_id)?;

            let changes = super::workflow_guard::collect_changes(&ticket, &updated);
            super::automations::fire_after_changes(
                &updated.id,
                &ticket,
                &changes,
                &config,
                &db,
                &branch,
                &repo_root,
            );

            let cycle_ids = db.find_cycle_ids_and_affected(&branch)?;
            if cycle_ids.contains(&args.id) {
                eprintln!(
                    "{} {} is now involved in a circular dependency — review its depends_on field",
                    "WARNING:".red().bold(),
                    args.id
                );
            }
            return Ok(());
        }

        // Errors found: prompt the user.
        eprint!("Abort edit (a) or re-open editor (e)? [a/e]: ");
        let choice = read_line()?.trim().to_lowercase();
        match choice.as_str() {
            "e" | "edit" => {
                // Loop: re-open the editor with the (already written) draft file.
                continue;
            }
            _ => {
                // Abort: restore the original file from what was on disk before
                // the editor opened — we need the pre-edit content.
                // The simplest safe approach: re-render from the original `ticket`.
                let original_content = parser::render_ticket(&ticket)?;
                std::fs::write(&path, original_content)?;
                anyhow::bail!("Edit aborted due to workflow rule violation(s).");
            }
        }
    }
}

fn print_edit_result(
    ticket: &ticketry_core::Ticket,
    repo_root: &std::path::Path,
    json: bool,
    display_id: &str,
) -> Result<()> {
    if json {
        let obj = serde_json::json!({
            "id": &ticket.id,
            "slug": &ticket.slug,
            "path": ticketry_core::relative(repo_root, &ticket.path),
            "full_path": ticketry_core::absolute(&ticket.path),
        });
        println!("{}", serde_json::to_string(&obj)?);
    } else {
        println!("Updated {}", display_id);
    }
    Ok(())
}

/// Read a single line from stdin.
fn read_line() -> Result<String> {
    let mut buf = String::new();
    std::io::stdin()
        .read_line(&mut buf)
        .map_err(|e| anyhow::anyhow!("Failed to read input: {e}"))?;
    Ok(buf)
}
