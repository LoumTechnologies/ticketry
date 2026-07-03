use anyhow::{bail, Result};
use chrono::Utc;
use clap::Args;
use ticketry_core::{parser, workflow::ProposedChange, Config, Database, Priority, Ticket};

use super::note::read_text_or_stdin;

#[derive(Args)]
pub struct FieldArgs {
    /// Ticket ID or slug
    pub id: String,

    /// Frontmatter field name: a custom field (e.g. `preferred-model`) or one
    /// of the built-ins with no dedicated flag (`priority`, `assignee`,
    /// `labels`, `parent_id`)
    pub key: String,

    /// New value to set (omit to read the current value; '-' reads from stdin)
    pub value: Option<String>,

    /// Remove the field from the ticket's frontmatter entirely
    #[arg(long, conflicts_with = "value")]
    pub unset: bool,

    /// Emit {"key", "value"} as JSON on stdout instead of prose
    #[arg(long)]
    pub json: bool,
}

pub fn run(args: FieldArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;

    let t = super::status::resolve_ticket(&db, &repo_root, &args.id, &branch)?;
    let mut ticket = parser::parse_ticket_file(&t.path, &branch)?;

    // These built-ins have no dedicated `edit`/`new` flag for non-interactive
    // use — `field` is their canonical setter, validated against the
    // ticket's real field type instead of being stashed in `extra`.
    match args.key.as_str() {
        "priority" => return run_priority(args, ticket, &repo_root, &config, &db, &branch),
        "assignee" => return run_assignee(args, ticket, &repo_root, &config, &db, &branch),
        "labels" => return run_labels(args, ticket, &repo_root, &config, &db, &branch),
        "parent_id" => return run_parent(args, ticket, &repo_root, &config, &db, &branch),
        _ => {}
    }

    if let Some(guidance) = canonical_field_guidance(&args.key) {
        bail!(
            "'{}' is a built-in ticket field and cannot be managed with `ticketry field`; {guidance}",
            args.key
        );
    }

    if args.unset {
        let removed = ticket.extra.remove(&args.key).is_some();
        if !removed {
            print_value(&args.key, None, args.json);
            return Ok(());
        }

        let before = ticket.clone();
        ticket.updated_at = Utc::now();
        let content = parser::render_ticket(&ticket)?;
        std::fs::write(&ticket.path, content)?;
        db.upsert_ticket(&ticket)?;
        let change = ProposedChange::FieldSet {
            name: args.key.clone(),
            value: serde_json::Value::Null,
        };
        super::automations::fire_after_changes(
            &ticket.id,
            &before,
            &[change],
            &config,
            &db,
            &branch,
            &repo_root,
        );
        print_value(&args.key, None, args.json);
        return Ok(());
    }

    match args.value {
        // ── Get mode: `ticketry field <id> <key>` ───────────────────────
        None => {
            print_value(&args.key, ticket.extra.get(&args.key), args.json);
        }
        // ── Set mode: `ticketry field <id> <key> <value>` ───────────────
        Some(raw) => {
            let text = read_text_or_stdin(&raw)?;
            let yaml_value: serde_yaml::Value =
                serde_yaml::from_str(&text).unwrap_or(serde_yaml::Value::String(text.clone()));
            let json_value = yaml_to_json(&yaml_value);

            let before = ticket.clone();
            ticket.extra.insert(args.key.clone(), yaml_value.clone());

            // task-92 field schema guard, validated against the post-mutation
            // ticket so a bad value (wrong enum/pattern) is caught before writing.
            if super::workflow_guard::check_field_schema_violations(&ticket, &config) {
                bail!("Field schema violation(s) blocked the field set.");
            }
            let change = ProposedChange::FieldSet {
                name: args.key.clone(),
                value: json_value,
            };
            if super::workflow_guard::check_violations(&ticket, &change, &config) {
                bail!("Workflow rule violation(s) blocked the field set.");
            }

            ticket.updated_at = Utc::now();
            let content = parser::render_ticket(&ticket)?;
            std::fs::write(&ticket.path, content)?;
            db.upsert_ticket(&ticket)?;
            super::automations::fire_after_changes(
                &ticket.id,
                &before,
                &[change],
                &config,
                &db,
                &branch,
                &repo_root,
            );
            print_value(&args.key, Some(&yaml_value), args.json);
        }
    }

    Ok(())
}

/// Get/set/unset the built-in `priority` field. Unlike other built-ins,
/// `priority` has no dedicated `new`/`edit` flag — `field` is its canonical
/// setter — so it's validated against the [`Priority`] enum instead of being
/// stashed in `extra`.
fn run_priority(
    args: FieldArgs,
    mut ticket: Ticket,
    repo_root: &std::path::Path,
    config: &Config,
    db: &Database,
    branch: &str,
) -> Result<()> {
    if args.unset {
        if ticket.priority.is_none() {
            print_value("priority", None, args.json);
            return Ok(());
        }

        let before = ticket.clone();
        ticket.priority = None;
        ticket.updated_at = Utc::now();
        persist(&ticket, db)?;
        let change = ProposedChange::FieldSet {
            name: "priority".to_string(),
            value: serde_json::Value::Null,
        };
        super::automations::fire_after_changes(
            &ticket.id,
            &before,
            &[change],
            config,
            db,
            branch,
            repo_root,
        );
        print_value("priority", None, args.json);
        return Ok(());
    }

    match args.value {
        // ── Get mode: `ticketry field <id> priority` ────────────────────
        None => {
            let current = ticket
                .priority
                .as_ref()
                .map(|p| serde_yaml::Value::String(p.to_string()));
            print_value("priority", current.as_ref(), args.json);
        }
        // ── Set mode: `ticketry field <id> priority <value>` ────────────
        Some(raw) => {
            let text = read_text_or_stdin(&raw)?;
            let parsed: Priority = text.trim().parse().map_err(|e: String| {
                anyhow::anyhow!("{e}; valid values: critical, high, medium, low")
            })?;

            let before = ticket.clone();
            ticket.priority = Some(parsed);

            if super::workflow_guard::check_field_schema_violations(&ticket, config) {
                bail!("Field schema violation(s) blocked the field set.");
            }
            let display = ticket.priority.as_ref().unwrap().to_string();
            let change = ProposedChange::FieldSet {
                name: "priority".to_string(),
                value: serde_json::Value::String(display.clone()),
            };
            if super::workflow_guard::check_violations(&ticket, &change, config) {
                bail!("Workflow rule violation(s) blocked the field set.");
            }

            ticket.updated_at = Utc::now();
            persist(&ticket, db)?;
            super::automations::fire_after_changes(
                &ticket.id,
                &before,
                &[change],
                config,
                db,
                branch,
                repo_root,
            );
            print_value(
                "priority",
                Some(&serde_yaml::Value::String(display)),
                args.json,
            );
        }
    }

    Ok(())
}

/// Get/set/unset the built-in `assignee` field. Same shape as `priority`,
/// but any non-empty string is valid.
fn run_assignee(
    args: FieldArgs,
    mut ticket: Ticket,
    repo_root: &std::path::Path,
    config: &Config,
    db: &Database,
    branch: &str,
) -> Result<()> {
    if args.unset {
        if ticket.assignee.is_none() {
            print_value("assignee", None, args.json);
            return Ok(());
        }

        let before = ticket.clone();
        ticket.assignee = None;
        ticket.updated_at = Utc::now();
        persist(&ticket, db)?;
        let change = ProposedChange::FieldSet {
            name: "assignee".to_string(),
            value: serde_json::Value::Null,
        };
        super::automations::fire_after_changes(
            &ticket.id,
            &before,
            &[change],
            config,
            db,
            branch,
            repo_root,
        );
        print_value("assignee", None, args.json);
        return Ok(());
    }

    match args.value {
        // ── Get mode: `ticketry field <id> assignee` ────────────────────
        None => {
            let current = ticket
                .assignee
                .as_ref()
                .map(|a| serde_yaml::Value::String(a.clone()));
            print_value("assignee", current.as_ref(), args.json);
        }
        // ── Set mode: `ticketry field <id> assignee <value>` ────────────
        Some(raw) => {
            let text = read_text_or_stdin(&raw)?;
            let trimmed = text.trim().to_string();
            if trimmed.is_empty() {
                bail!("assignee cannot be empty; use --unset to clear it");
            }

            let before = ticket.clone();
            ticket.assignee = Some(trimmed.clone());

            if super::workflow_guard::check_field_schema_violations(&ticket, config) {
                bail!("Field schema violation(s) blocked the field set.");
            }
            let change = ProposedChange::FieldSet {
                name: "assignee".to_string(),
                value: serde_json::Value::String(trimmed.clone()),
            };
            if super::workflow_guard::check_violations(&ticket, &change, config) {
                bail!("Workflow rule violation(s) blocked the field set.");
            }

            ticket.updated_at = Utc::now();
            persist(&ticket, db)?;
            super::automations::fire_after_changes(
                &ticket.id,
                &before,
                &[change],
                config,
                db,
                branch,
                repo_root,
            );
            print_value(
                "assignee",
                Some(&serde_yaml::Value::String(trimmed)),
                args.json,
            );
        }
    }

    Ok(())
}

/// Get/set/unset the built-in `labels` field. `value` is a comma-separated
/// list that **replaces** the entire label set — there is no incremental
/// add/remove, matching `field`'s general "set the whole value" shape.
fn run_labels(
    args: FieldArgs,
    mut ticket: Ticket,
    repo_root: &std::path::Path,
    config: &Config,
    db: &Database,
    branch: &str,
) -> Result<()> {
    if args.unset {
        if ticket.labels.is_empty() {
            print_value("labels", None, args.json);
            return Ok(());
        }

        let before = ticket.clone();
        ticket.labels.clear();
        ticket.updated_at = Utc::now();
        persist(&ticket, db)?;
        let change = ProposedChange::FieldSet {
            name: "labels".to_string(),
            value: serde_json::Value::Null,
        };
        super::automations::fire_after_changes(
            &ticket.id,
            &before,
            &[change],
            config,
            db,
            branch,
            repo_root,
        );
        print_value("labels", None, args.json);
        return Ok(());
    }

    match args.value {
        // ── Get mode: `ticketry field <id> labels` ──────────────────────
        None => {
            let current = (!ticket.labels.is_empty()).then(|| {
                serde_yaml::Value::Sequence(
                    ticket
                        .labels
                        .iter()
                        .cloned()
                        .map(serde_yaml::Value::String)
                        .collect(),
                )
            });
            print_value("labels", current.as_ref(), args.json);
        }
        // ── Set mode: `ticketry field <id> labels <a,b,c>` ──────────────
        Some(raw) => {
            let text = read_text_or_stdin(&raw)?;
            let labels: Vec<String> = text
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if labels.is_empty() {
                bail!("no labels given; use --unset to clear the label list");
            }

            let before = ticket.clone();
            ticket.labels = labels.clone();

            if super::workflow_guard::check_field_schema_violations(&ticket, config) {
                bail!("Field schema violation(s) blocked the field set.");
            }
            let change = ProposedChange::FieldSet {
                name: "labels".to_string(),
                value: serde_json::Value::Array(
                    labels
                        .iter()
                        .cloned()
                        .map(serde_json::Value::String)
                        .collect(),
                ),
            };
            if super::workflow_guard::check_violations(&ticket, &change, config) {
                bail!("Workflow rule violation(s) blocked the field set.");
            }

            ticket.updated_at = Utc::now();
            persist(&ticket, db)?;
            super::automations::fire_after_changes(
                &ticket.id,
                &before,
                &[change],
                config,
                db,
                branch,
                repo_root,
            );
            let display = serde_yaml::Value::Sequence(
                labels.into_iter().map(serde_yaml::Value::String).collect(),
            );
            print_value("labels", Some(&display), args.json);
        }
    }

    Ok(())
}

/// Get/set/unset the built-in `parent_id` field (reparenting). Resolves a
/// slug-or-UUID reference, blocks self-parenting and ancestor cycles, and
/// runs the same `allowed_children` hierarchy check `new --parent` and
/// `edit`'s interactive flow already enforce.
fn run_parent(
    args: FieldArgs,
    mut ticket: Ticket,
    repo_root: &std::path::Path,
    config: &Config,
    db: &Database,
    branch: &str,
) -> Result<()> {
    if args.unset {
        if ticket.parent_id.is_none() {
            print_value("parent_id", None, args.json);
            return Ok(());
        }

        let before = ticket.clone();
        ticket.parent_id = None;
        ticket.updated_at = Utc::now();
        persist(&ticket, db)?;
        let change = ProposedChange::FieldSet {
            name: "parent_id".to_string(),
            value: serde_json::Value::Null,
        };
        super::automations::fire_after_changes(
            &ticket.id,
            &before,
            &[change],
            config,
            db,
            branch,
            repo_root,
        );
        print_value("parent_id", None, args.json);
        return Ok(());
    }

    match args.value {
        // ── Get mode: `ticketry field <id> parent_id` ───────────────────
        None => {
            let current = ticket
                .parent_id
                .as_ref()
                .map(|p| serde_yaml::Value::String(p.clone()));
            print_value("parent_id", current.as_ref(), args.json);
        }
        // ── Set mode: `ticketry field <id> parent_id <value>` ───────────
        Some(raw) => {
            let text = read_text_or_stdin(&raw)?;
            let text = text.trim();
            let parent =
                super::status::resolve_ticket(db, repo_root, text, branch).map_err(|_| {
                    anyhow::anyhow!("Parent ticket '{}' not found on branch '{}'", text, branch)
                })?;

            if parent.id == ticket.id {
                bail!("A ticket cannot be its own parent.");
            }

            // Walk the proposed parent's ancestor chain to make sure `ticket`
            // isn't already one of its ancestors (which would create a cycle).
            let mut cursor = parent.parent_id.clone();
            let mut hops = 0;
            while let Some(pid) = cursor {
                if pid == ticket.id {
                    bail!(
                        "Setting parent to '{text}' would create a cycle: '{text}' is already a descendant of this ticket."
                    );
                }
                hops += 1;
                if hops > 10_000 {
                    bail!(
                        "Parent chain too deep or corrupted; aborting to avoid an infinite loop."
                    );
                }
                cursor = db.get_ticket(&pid, branch).ok().and_then(|t| t.parent_id);
            }

            if super::workflow_guard::check_hierarchy_violation(
                parent.ticket_type.as_deref(),
                ticket.ticket_type.as_deref(),
                config,
            ) {
                bail!(
                    "Hierarchy constraint violated: '{text}' does not allow children of type {:?}.",
                    ticket.ticket_type,
                );
            }

            let before = ticket.clone();
            ticket.parent_id = Some(parent.id.clone());

            if super::workflow_guard::check_field_schema_violations(&ticket, config) {
                bail!("Field schema violation(s) blocked the field set.");
            }
            let change = ProposedChange::FieldSet {
                name: "parent_id".to_string(),
                value: serde_json::Value::String(parent.id.clone()),
            };
            if super::workflow_guard::check_violations(&ticket, &change, config) {
                bail!("Workflow rule violation(s) blocked the field set.");
            }

            ticket.updated_at = Utc::now();
            persist(&ticket, db)?;
            super::automations::fire_after_changes(
                &ticket.id,
                &before,
                &[change],
                config,
                db,
                branch,
                repo_root,
            );
            print_value(
                "parent_id",
                Some(&serde_yaml::Value::String(parent.id)),
                args.json,
            );
        }
    }

    Ok(())
}

fn persist(ticket: &Ticket, db: &Database) -> Result<()> {
    let content = parser::render_ticket(ticket)?;
    std::fs::write(&ticket.path, content)?;
    db.upsert_ticket(ticket)?;
    Ok(())
}

fn canonical_field_guidance(key: &str) -> Option<&'static str> {
    match key {
        "title" => Some("use `ticketry edit <id> --title <value>` to rename a ticket"),
        "status" => Some("use `ticketry status <id> <status>` to change status"),
        "acceptance_criteria"
        | "plan"
        | "notes"
        | "final_summary"
        | "references"
        | "ticket_type"
        | "type"
        | "id"
        | "slug"
        | "is_milestone"
        | "milestones"
        | "relations"
        | "depends_on"
        | "created_at"
        | "updated_at" => Some("edit the ticket with `ticketry edit <id>`"),
        "branch" | "author" | "path" | "full_path" | "file" => {
            Some("this value is derived by ticketry and must not be stored in YAML")
        }
        _ => None,
    }
}

fn print_value(key: &str, value: Option<&serde_yaml::Value>, json: bool) {
    if json {
        let json_value = value.map(yaml_to_json).unwrap_or(serde_json::Value::Null);
        let out = serde_json::json!({ "key": key, "value": json_value });
        println!("{}", serde_json::to_string(&out).unwrap());
        return;
    }

    match value {
        Some(v) => println!("{}: {}", key, yaml_display(v)),
        None => println!("{key}: -"),
    }
}

fn yaml_display(v: &serde_yaml::Value) -> String {
    match v {
        serde_yaml::Value::String(s) => s.clone(),
        serde_yaml::Value::Number(n) => n.to_string(),
        serde_yaml::Value::Bool(b) => b.to_string(),
        serde_yaml::Value::Null => "-".to_string(),
        serde_yaml::Value::Sequence(items) => items
            .iter()
            .map(yaml_display)
            .collect::<Vec<_>>()
            .join(", "),
        other => format!("{other:?}"),
    }
}

fn yaml_to_json(v: &serde_yaml::Value) -> serde_json::Value {
    // Convert serde_yaml::Value -> serde_json::Value via a JSON round-trip.
    serde_json::to_string(v)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(serde_json::Value::Null)
}
