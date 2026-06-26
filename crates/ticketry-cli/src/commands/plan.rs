//! task-126: `ticketry plan apply <plan.yaml>` — create a milestone, N
//! tickets, and the dependency edges among them in one atomic operation.
//!
//! Tickets are referenced by a local `alias`; ticketry assigns the real slugs
//! and wires the `depends_on` graph. Forward references are allowed (a ticket
//! may depend on an alias defined later in the file) because we resolve the
//! full alias set, assign every slug, and only then translate the dependency
//! edges.
//!
//! Milestone reuse: the `milestone:` value is treated as a *title* and a brand
//! new milestone is always created (matching `milestone new`). Existing
//! milestones are never reused.
//!
//! Atomicity: validation (unique aliases, known dependency aliases, acyclic
//! graph) runs before any file is written, so most failures occur pre-write.
//! Every file actually created (milestone + tickets) is tracked; if any later
//! step fails, all created files are removed before returning the error so no
//! partial graph is left on disk.

use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use ticketry_core::{parser, templates};

#[derive(Args)]
pub struct PlanArgs {
    #[command(subcommand)]
    pub subcommand: PlanCmd,
}

#[derive(Subcommand)]
pub enum PlanCmd {
    /// Apply a declarative YAML plan: create a milestone, its tickets, and the
    /// dependency edges among them in one atomic operation.
    Apply(PlanApplyArgs),
}

#[derive(Args)]
pub struct PlanApplyArgs {
    /// Path to the plan YAML file.
    pub plan: PathBuf,

    /// Emit a JSON object mapping each alias to
    /// `{"id","slug","path","full_path"}` on stdout instead of prose.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Deserialize)]
struct PlanSpec {
    milestone: String,
    #[serde(default)]
    tickets: Vec<PlanTicket>,
}

#[derive(Debug, Deserialize)]
struct PlanTicket {
    alias: String,
    title: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    depends_on: Option<Vec<String>>,
}

pub fn run(args: PlanArgs) -> Result<()> {
    match args.subcommand {
        PlanCmd::Apply(a) => cmd_apply(a),
    }
}

/// Detect a cycle in the alias dependency graph. Returns the cycle path (e.g.
/// `["a", "b", "a"]`) if one exists.
fn find_alias_cycle(deps: &HashMap<String, Vec<String>>) -> Option<Vec<String>> {
    // States: 0 = unvisited, 1 = on current DFS stack, 2 = fully explored.
    let mut state: HashMap<&str, u8> = HashMap::new();
    let mut stack: Vec<String> = Vec::new();

    fn dfs<'a>(
        node: &'a str,
        deps: &'a HashMap<String, Vec<String>>,
        state: &mut HashMap<&'a str, u8>,
        stack: &mut Vec<String>,
    ) -> Option<Vec<String>> {
        state.insert(node, 1);
        stack.push(node.to_string());
        if let Some(children) = deps.get(node) {
            for child in children {
                match state.get(child.as_str()).copied().unwrap_or(0) {
                    1 => {
                        // Found a back-edge: build the cycle path from the stack.
                        let start = stack.iter().position(|n| n == child).unwrap_or(0);
                        let mut cycle: Vec<String> = stack[start..].to_vec();
                        cycle.push(child.clone());
                        return Some(cycle);
                    }
                    0 => {
                        if let Some(c) = dfs(child, deps, state, stack) {
                            return Some(c);
                        }
                    }
                    _ => {}
                }
            }
        }
        stack.pop();
        state.insert(node, 2);
        None
    }

    let mut keys: Vec<&str> = deps.keys().map(|s| s.as_str()).collect();
    keys.sort_unstable();
    for node in keys {
        if state.get(node).copied().unwrap_or(0) == 0 {
            if let Some(c) = dfs(node, deps, &mut state, &mut stack) {
                return Some(c);
            }
        }
    }
    None
}

fn cmd_apply(args: PlanApplyArgs) -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;

    // ── Parse the plan ────────────────────────────────────────────────────
    let raw = std::fs::read_to_string(&args.plan)
        .with_context(|| format!("failed to read plan file '{}'", args.plan.display()))?;
    let spec: PlanSpec = serde_yaml::from_str(&raw)
        .with_context(|| format!("failed to parse plan YAML '{}'", args.plan.display()))?;

    if spec.milestone.trim().is_empty() {
        bail!("plan must specify a non-empty `milestone:` title");
    }
    if spec.tickets.is_empty() {
        bail!("plan must specify at least one ticket under `tickets:`");
    }

    // ── Validate aliases (uniqueness + known dependency references) ────────
    let mut alias_set: HashSet<&str> = HashSet::new();
    for t in &spec.tickets {
        if t.alias.trim().is_empty() {
            bail!("every ticket must have a non-empty `alias`");
        }
        if !alias_set.insert(t.alias.as_str()) {
            bail!("duplicate alias '{}' in plan", t.alias);
        }
    }

    // Build the alias dependency graph and check every reference is known.
    let mut dep_graph: HashMap<String, Vec<String>> = HashMap::new();
    for t in &spec.tickets {
        let deps = t.depends_on.clone().unwrap_or_default();
        for d in &deps {
            if !alias_set.contains(d.as_str()) {
                bail!("ticket '{}' depends_on unknown alias '{}'", t.alias, d);
            }
        }
        dep_graph.insert(t.alias.clone(), deps);
    }

    // ── Detect cycles before touching disk ────────────────────────────────
    if let Some(cycle) = find_alias_cycle(&dep_graph) {
        bail!("circular dependency detected: {}", cycle.join(" → "));
    }

    let status = config.statuses.default.clone();
    if !config.is_valid_status(&status) {
        bail!("Invalid default status '{}'", status);
    }

    // ── Assign all slugs up front ─────────────────────────────────────────
    // `next_slug` derives the next number from the indexed tickets. For a batch
    // we compute the base once, then assign sequential slugs so every ticket
    // gets a distinct slug (rather than N tickets all claiming the same one).
    let base_slug = config.next_slug(&db, &branch, false, None)?;
    let id_prefix = config.ticket.id_prefix.clone();
    let base_num: u64 = base_slug
        .strip_prefix(&format!("{id_prefix}-"))
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| anyhow::anyhow!("could not parse base slug '{base_slug}'"))?;

    // alias → assigned slug (known before any write, used to wire depends_on).
    let mut alias_slug: HashMap<&str, String> = HashMap::new();
    for (i, t) in spec.tickets.iter().enumerate() {
        let slug = format!("{id_prefix}-{}", base_num + i as u64);
        alias_slug.insert(t.alias.as_str(), slug);
    }

    let dir = config.default_ticket_dir(&repo_root);
    std::fs::create_dir_all(&dir)?;

    // Track every file we create so we can roll back atomically on failure.
    let mut created_paths: Vec<PathBuf> = Vec::new();

    // The result map is built as we go.
    let mut result: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();

    let outcome = (|| -> Result<String> {
        // ── Create the milestone ──────────────────────────────────────────
        let ms_slug = config.next_slug(&db, &branch, true, None)?;
        let ms_path = dir.join(format!("{ms_slug}.task.md"));
        if ms_path.exists() {
            bail!("milestone file already exists: {}", ms_path.display());
        }
        let ms_content = parser::new_ticket_content(
            &ms_slug,
            &status,
            None,
            false,
            &spec.milestone,
            &[],
            &[],
            &[],
            Some("milestone"),
            None,
        )?;
        std::fs::write(&ms_path, &ms_content)?;
        created_paths.push(ms_path.clone());
        let ms_ticket = parser::parse_ticket_file(&ms_path, &branch)?;
        db.upsert_ticket(&ms_ticket)?;
        let milestone_id = ms_ticket.id.clone();

        // ── Create each ticket, linked to the milestone, with dep edges ───
        for t in &spec.tickets {
            let slug = alias_slug.get(t.alias.as_str()).unwrap().clone();
            let file_path = dir.join(format!("{slug}.task.md"));
            if file_path.exists() {
                bail!("file already exists: {}", file_path.display());
            }

            // Translate alias dependencies into the assigned slugs. Forward
            // references work because every slug is assigned above before any
            // wiring happens. Storing slugs matches single-ticket `new
            // --depends-on`; the indexer normalizes them to UUIDs.
            let dep_slugs: Vec<String> = t
                .depends_on
                .clone()
                .unwrap_or_default()
                .iter()
                .map(|a| alias_slug.get(a.as_str()).unwrap().clone())
                .collect();

            // task-120/121: explicit body wins; otherwise fall back to the
            // type template (implicit "task").
            let body = match &t.body {
                Some(b) => b.clone(),
                None => templates::resolve_body_from_template(
                    &repo_root,
                    Some("task"),
                    &t.title,
                    &slug,
                    None,
                ),
            };

            let content = parser::new_ticket_content(
                &slug,
                &status,
                None,
                false,
                &t.title,
                std::slice::from_ref(&milestone_id),
                &dep_slugs,
                &config.ticket.definition_of_done,
                None,
                Some(&body),
            )?;
            std::fs::write(&file_path, &content)?;
            created_paths.push(file_path.clone());

            let ticket = parser::parse_ticket_file(&file_path, &branch)?;
            db.upsert_ticket(&ticket)?;

            result.insert(
                t.alias.clone(),
                serde_json::json!({
                    "id": &ticket.id,
                    "slug": &slug,
                    "path": ticketry_core::relative(&repo_root, &file_path),
                    "full_path": ticketry_core::absolute(&file_path),
                }),
            );
        }

        Ok(milestone_id)
    })();

    let milestone_id = match outcome {
        Ok(id) => id,
        Err(e) => {
            // Roll back: remove every file we created so no partial graph
            // remains on disk.
            for p in created_paths.iter().rev() {
                let _ = std::fs::remove_file(p);
            }
            return Err(e);
        }
    };

    // ── Output ────────────────────────────────────────────────────────────
    if args.json {
        println!("{}", serde_json::to_string(&result)?);
    } else {
        println!(
            "Created milestone '{}' ({}) with {} ticket(s):",
            spec.milestone,
            milestone_id,
            spec.tickets.len()
        );
        for t in &spec.tickets {
            let slug = alias_slug.get(t.alias.as_str()).unwrap();
            let deps = t.depends_on.clone().unwrap_or_default();
            if deps.is_empty() {
                println!("  {slug:12} ({}) {}", t.alias, t.title);
            } else {
                println!(
                    "  {slug:12} ({}) {}  ← depends_on {}",
                    t.alias,
                    t.title,
                    deps.join(", ")
                );
            }
        }
    }

    Ok(())
}
