use anyhow::{bail, Result};
use chrono::Utc;
use clap::Args;
use ticketry_core::{parser, workflow::ProposedChange};

use super::note::read_text_or_stdin;

#[derive(Args)]
pub struct FieldArgs {
    /// Ticket ID or slug
    pub id: String,

    /// Custom frontmatter field name (e.g. `preferred-model`)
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

fn canonical_field_guidance(key: &str) -> Option<&'static str> {
    match key {
        "title" => Some("use `ticketry edit <id> --title <value>` to rename a ticket"),
        "status" => Some("use `ticketry status <id> <status>` to change status"),
        "assignee"
        | "labels"
        | "priority"
        | "acceptance_criteria"
        | "plan"
        | "notes"
        | "final_summary"
        | "references"
        | "ticket_type"
        | "type"
        | "id"
        | "slug"
        | "parent_id"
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
