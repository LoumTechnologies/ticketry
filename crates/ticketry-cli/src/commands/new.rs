use anyhow::{bail, Context, Result};
use clap::Args;
use std::path::PathBuf;
use ticketry_core::{parser, templates};

#[derive(Args)]
pub struct NewArgs {
    /// Ticket title
    pub title: String,

    /// Initial status (defaults to config default)
    #[arg(short, long)]
    pub status: Option<String>,

    /// Parent ticket ID (creates a child ticket)
    #[arg(short, long)]
    pub parent: Option<String>,

    /// Milestone IDs to associate (comma-separated or repeated flag)
    #[arg(short, long, value_delimiter = ',')]
    pub milestone: Vec<String>,

    /// Ticket IDs this ticket depends on (comma-separated or repeated flag)
    #[arg(short, long, value_delimiter = ',')]
    pub depends_on: Vec<String>,

    /// Directory or file path where the ticket file should be created.
    /// Defaults to the `default_location` in .ticketry.toml.
    /// If a directory is given, the file is named `{id}.task.md` inside it.
    #[arg(long)]
    pub path: Option<PathBuf>,

    /// Open the new ticket in $EDITOR immediately
    #[arg(short, long)]
    pub edit: bool,

    /// Ticket type (must match a configured [[ticket_types]]).
    /// If omitted, uses default_type from [ticket] config.
    #[arg(long)]
    pub r#type: Option<String>,

    /// Emit a JSON object ({"id","slug","path","full_path"}) on stdout instead
    /// of prose. No other output is written to stdout in this mode.
    #[arg(long)]
    pub json: bool,

    /// Inline body text written below the frontmatter. Wins over the type
    /// template. Mutually exclusive with --body-file.
    #[arg(long, conflicts_with = "body_file")]
    pub body: Option<String>,

    /// Read the body from a file; the special value `-` reads from STDIN.
    /// Wins over the type template. Mutually exclusive with --body.
    #[arg(long)]
    pub body_file: Option<PathBuf>,
}

/// task-123: resolve the slug prefix for a built-in ticket type (`decision`,
/// `doc`) from the existing `[ticket]` config fields. Returns `None` for any
/// type that is not a built-in, so callers can fall through to the configured
/// `[[ticket_types]]` lookup / error path.
fn builtin_type_prefix(config: &ticketry_core::Config, ticket_type: &str) -> Option<String> {
    match ticket_type {
        "decision" => Some(config.ticket.decision_prefix.clone()),
        "doc" => Some(config.ticket.doc_prefix.clone()),
        _ => None,
    }
}

pub fn run(args: NewArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;

    let status = args
        .status
        .unwrap_or_else(|| config.statuses.default.clone());

    if !config.is_valid_status(&status) {
        bail!(
            "Invalid status '{}'. Valid statuses: {}",
            status,
            config.statuses.list.join(", ")
        );
    }

    // task-96: Determine ticket type and validate it.
    // task-123: `decision` and `doc` are built-in first-class types that work
    // without any `[[ticket_types]]` config. A configured entry (if present)
    // takes precedence; otherwise the built-in prefix is sourced from the
    // existing `[ticket].decision_prefix` / `doc_prefix` config fields.
    let ticket_type = args.r#type.or_else(|| config.ticket.default_type.clone());
    let type_prefix: Option<String> = if let Some(ref tt) = ticket_type {
        if let Some(type_config) = config.ticket_types.iter().find(|t| &t.name == tt) {
            Some(type_config.prefix.clone())
        } else if let Some(prefix) = builtin_type_prefix(&config, tt) {
            Some(prefix)
        } else {
            let mut valid_types: Vec<&str> = config
                .ticket_types
                .iter()
                .map(|t| t.name.as_str())
                .collect();
            // Surface the built-in types alongside configured ones.
            valid_types.push("decision");
            valid_types.push("doc");
            bail!(
                "Invalid ticket type '{}'. Valid types: {}",
                tt,
                valid_types.join(", ")
            );
        }
    } else {
        None
    };

    let (slug, parent_id) = match args.parent {
        Some(ref parent_id) => {
            let parent_ticket = db.get_ticket(parent_id, &branch).map_err(|_| {
                anyhow::anyhow!(
                    "Parent ticket '{}' not found on branch '{}'",
                    parent_id,
                    branch
                )
            })?;
            // task-93: hierarchy enforcement — validate allowed_children
            if super::workflow_guard::check_hierarchy_violation(
                parent_ticket.ticket_type.as_deref(),
                ticket_type.as_deref(),
                &config,
            ) {
                bail!("Hierarchy constraint violated; ticket not created.");
            }
            let child_slug = db.next_child_id(parent_id, &branch)?;
            (child_slug, Some(parent_id.as_str()))
        }
        None => {
            let slug = config.next_slug(&db, &branch, false, type_prefix.as_deref())?;
            (slug, None)
        }
    };

    if !args.depends_on.is_empty() {
        if let Some(cycle) = db.check_would_create_cycle(&branch, &slug, &args.depends_on)? {
            bail!("Circular dependency detected: {}", cycle.join(" → "));
        }
    }

    // task-127: resolve each -m milestone reference (slug or UUID) to its
    // milestone UUID. Membership is written canonically as `relations.contains`
    // (see new_ticket_content), which is the form the indexer joins on. Writing
    // the raw slug (or the legacy top-level `milestones:` list) silently fails to
    // link the ticket and trips the MILESTONE_MIGRATION health warning.
    let mut milestone_ids: Vec<String> = Vec::with_capacity(args.milestone.len());
    for reference in &args.milestone {
        let resolved = match db.resolve_milestone_slug(&branch, reference)? {
            Some(uuid) => uuid,
            None => match db.get_ticket(reference, &branch) {
                Ok(t) if t.is_milestone => t.id,
                Ok(_) => bail!("'{}' is not a milestone", reference),
                Err(_) => bail!("Milestone '{}' not found on branch '{}'", reference, branch),
            },
        };
        if !milestone_ids.contains(&resolved) {
            milestone_ids.push(resolved);
        }
    }

    let file_path = resolve_ticket_path(&args.path, &repo_root, &config, &slug, false)?;

    if let Some(parent) = file_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    if file_path.exists() {
        bail!("File already exists: {}", file_path.display());
    }

    // task-121: apply the type's body template. The implicit default ticket
    // type is "task" (matching the shipped `.ticketry/templates/task.md`), so
    // fall back to it for template lookup even when neither `--type` nor
    // `[ticket].default_type` is configured — otherwise the lookup resolves to
    // `default.md` and the documented template is dead code. This only affects
    // which template file is consulted; the type written to frontmatter
    // (`ticket_type`) is unchanged. An explicit body (task-120's
    // `--body`/`--body-file`) must win over the template: resolve it only when
    // no explicit body was supplied so that path stays clean.
    // task-120: an explicit body supplied via --body or --body-file (the two
    // are mutually exclusive, enforced by clap's `conflicts_with`). `--body-file
    // -` reads the whole of STDIN. When supplied, this body wins over the type
    // template below.
    let explicit_body: Option<String> = match (args.body, args.body_file) {
        (Some(text), _) => Some(text),
        (None, Some(path)) => {
            if path.as_os_str() == "-" {
                let mut buf = String::new();
                std::io::Read::read_to_string(&mut std::io::stdin(), &mut buf)
                    .context("failed to read body from stdin")?;
                Some(buf)
            } else {
                let contents = std::fs::read_to_string(&path)
                    .with_context(|| format!("failed to read --body-file '{}'", path.display()))?;
                Some(contents)
            }
        }
        (None, None) => None,
    };
    let body = match explicit_body {
        Some(b) => b,
        None => {
            let template_type = ticket_type.as_deref().unwrap_or("task");
            templates::resolve_body_from_template(
                &repo_root,
                Some(template_type),
                &args.title,
                &slug,
                None,
            )
        }
    };
    let content = parser::new_ticket_content(
        &slug,
        &status,
        parent_id,
        false,
        &args.title,
        &milestone_ids,
        &args.depends_on,
        &config.ticket.definition_of_done,
        ticket_type.as_deref(),
        Some(&body),
    )?;
    std::fs::write(&file_path, &content)?;

    if args.edit {
        open_in_editor(&file_path)?;
    }

    let ticket = parser::parse_ticket_file(&file_path, &branch)?;

    // --- task-92: field schema pre-write guard ---
    if super::workflow_guard::check_field_schema_violations(&ticket, &config) {
        // Remove the partially-written file so we don't leave stale state.
        let _ = std::fs::remove_file(&file_path);
        anyhow::bail!("Field schema violation(s) blocked ticket creation.");
    }
    // --- end task-92 ---

    // --- task-99: body heading rule pre-write guard ---
    if super::workflow_guard::check_body_rule_violations(&ticket, &config) {
        let _ = std::fs::remove_file(&file_path);
        bail!("Body rule violation(s) blocked ticket creation.");
    }
    // --- end task-99 ---

    db.upsert_ticket(&ticket)?;

    if args.json {
        let obj = serde_json::json!({
            "id": &ticket.id,
            "slug": &slug,
            "path": ticketry_core::relative(&repo_root, &file_path),
            "full_path": ticketry_core::absolute(&file_path),
        });
        println!("{}", serde_json::to_string(&obj)?);
    } else {
        println!(
            "Created {} ({}) — {}",
            slug,
            &ticket.id,
            file_path.display()
        );
    }

    // Warn if body is below min_body threshold (stderr only).
    check_min_body(&config, &ticket.description, &slug);

    Ok(())
}

/// Print a warning if the ticket body is shorter than the configured minimum.
pub(crate) fn check_min_body(config: &ticketry_core::Config, body: &str, slug: &str) {
    if let Some(min) = config.ticket.min_body {
        let trimmed = body.trim();
        if trimmed.len() < min {
            eprintln!(
                "Warning: ticket '{}' body is {} chars (minimum is {}). \
                 Consider adding acceptance criteria or a `See parent:` reference.",
                slug,
                trimmed.len(),
                min
            );
        }
    }
}

/// Resolve the output file path for a ticket.
/// If `path_arg` is given and is a directory, the file is `{dir}/{id}.task.md`.
/// If `path_arg` is given and is a file path (has `.md` suffix), use it directly.
/// Otherwise use `{default_location}/{id}.task.md`.
pub fn resolve_ticket_path(
    path_arg: &Option<PathBuf>,
    repo_root: &std::path::Path,
    config: &ticketry_core::Config,
    id: &str,
    is_milestone: bool,
) -> Result<PathBuf> {
    let ext = if is_milestone {
        ".milestone.md"
    } else {
        ".task.md"
    };
    let filename = format!("{id}{ext}");

    if let Some(p) = path_arg {
        let resolved = if p.is_absolute() {
            p.clone()
        } else {
            std::env::current_dir()?.join(p)
        };
        if resolved.is_dir() {
            return Ok(resolved.join(&filename));
        }
        return Ok(resolved);
    }

    Ok(config.default_ticket_dir(repo_root).join(&filename))
}

pub fn open_in_editor(path: &std::path::Path) -> Result<()> {
    let editor = std::env::var("EDITOR")
        .or_else(|_| std::env::var("VISUAL"))
        .unwrap_or_else(|_| "vi".to_string());
    let status = std::process::Command::new(&editor).arg(path).status()?;
    if !status.success() {
        bail!("Editor '{}' exited with non-zero status", editor);
    }
    Ok(())
}
