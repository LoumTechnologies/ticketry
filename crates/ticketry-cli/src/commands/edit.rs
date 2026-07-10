use anyhow::{Context, Result};
use clap::Args;
use colored::Colorize;
use std::collections::HashSet;
use std::io::IsTerminal;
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

    /// Add ticket IDs this ticket depends on (comma-separated or repeated flag).
    #[arg(long, value_delimiter = ',')]
    pub depends_on: Vec<String>,

    /// Remove ticket IDs from this ticket's dependencies (comma-separated or repeated flag).
    #[arg(long, value_delimiter = ',')]
    pub depends_on_remove: Vec<String>,

    /// Remove all dependencies before applying any --depends-on additions.
    #[arg(long)]
    pub depends_on_clear: bool,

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

    // Non-interactive replacement. When any mutation flag is supplied, build
    // the full new ticket, validate it, replace the file atomically, and
    // reindex once — no $EDITOR, no manual `ticketry index`.
    if args.body.is_some()
        || args.body_file.is_some()
        || args.title.is_some()
        || !args.depends_on.is_empty()
        || !args.depends_on_remove.is_empty()
        || args.depends_on_clear
    {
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

        let mut updated = ticket.clone();
        if let Some(title) = args.title {
            updated.title = title;
        }
        if let Some(body) = new_body {
            updated.description = body;
        }

        if args.depends_on_clear {
            updated.depends_on.clear();
        }
        if !args.depends_on_remove.is_empty() {
            let mut removals: HashSet<String> = args.depends_on_remove.iter().cloned().collect();
            removals.extend(db.resolve_dependency_ids(&branch, &args.depends_on_remove)?);
            updated.depends_on.retain(|dep| !removals.contains(dep));
        }
        if !args.depends_on.is_empty() {
            let additions = db.resolve_dependency_ids(&branch, &args.depends_on)?;
            for dep in additions {
                if !updated.depends_on.contains(&dep) {
                    updated.depends_on.push(dep);
                }
            }
        }

        if updated.title == ticket.title
            && updated.description == ticket.description
            && updated.depends_on == ticket.depends_on
        {
            print_edit_result(&ticket, &repo_root, args.json, &display_id)?;
            return Ok(());
        }

        if let Some(cycle) = db.check_would_have_cycle(&branch, &updated.id, &updated.depends_on)? {
            anyhow::bail!("Circular dependency detected: {}", cycle.join(" → "));
        }

        updated.updated_at = chrono::Utc::now();

        let mut has_error = false;
        // task-92: field schema guard
        if super::workflow_guard::check_field_schema_violations(&updated, &config) {
            has_error = true;
        }
        // task-99: body heading rule guard
        if super::workflow_guard::check_body_rule_violations(&updated, &config) {
            has_error = true;
        }

        if has_error {
            anyhow::bail!("Body update rejected due to rule violation(s).");
        }

        let original_content = std::fs::read_to_string(&path)?;
        let rendered = parser::render_ticket(&updated)?;
        atomic_write(&path, &rendered)?;

        // Re-parse from disk so the index reflects exactly what was written.
        let parsed = match parser::parse_ticket_file(&path, &branch) {
            Ok(parsed) => parsed,
            Err(err) => {
                let _ = atomic_write(&path, &original_content);
                return Err(err.into());
            }
        };
        if let Err(err) = db.upsert_ticket(&parsed) {
            let _ = atomic_write(&path, &original_content);
            return Err(err.into());
        }
        print_edit_result(&parsed, &repo_root, args.json, &display_id)?;
        return Ok(());
    }

    // No mutation flags were given, so we'd fall through to opening $EDITOR
    // interactively. With no TTY attached (piped/scripted/agent invocation)
    // that editor process blocks forever waiting for input nobody can
    // provide. Fail fast instead of hanging.
    if !std::io::stdin().is_terminal() {
        anyhow::bail!(
            "Refusing to open an interactive editor: stdin is not a terminal.\n\
             Pass --title, --body, --body-file, --depends-on, --depends-on-remove, \
             or --depends-on-clear to edit non-interactively."
        );
    }

    loop {
        super::new::open_in_editor(&path)?;

        let updated = parser::parse_ticket_file(&path, &branch)?;

        // Build proposed changes and evaluate rules.
        // Priority: status transition takes precedence; field changes are secondary.
        let changes = super::workflow_guard::collect_changes(&ticket, &updated);
        let mut has_error = false;
        for change in &changes {
            if super::workflow_guard::check_violations(&updated, change, &config) {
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

fn atomic_write(path: &std::path::Path, content: &str) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("cannot atomically write path without parent"))?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| anyhow::anyhow!("cannot atomically write non-UTF-8 path"))?;
    let tmp_path = parent.join(format!(".{file_name}.tmp-{}", std::process::id()));
    std::fs::write(&tmp_path, content)
        .with_context(|| format!("failed to write temporary file '{}'", tmp_path.display()))?;
    std::fs::rename(&tmp_path, path)
        .with_context(|| format!("failed to replace '{}'", path.display()))?;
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
