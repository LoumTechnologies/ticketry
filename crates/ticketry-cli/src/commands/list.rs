use anyhow::Result;
use clap::{Args, Subcommand};
use colored::Colorize;
use comfy_table::{presets::UTF8_BORDERS_ONLY, Cell, Color, ColumnConstraint, Table, Width};
use ticketry_core::db::{FieldFilter, SlugDisplay, SortSpec};
use ticketry_core::TicketFilter;

#[derive(Subcommand)]
pub enum ListCommand {
    /// Show tickets with no unfinished dependencies
    Next {
        /// Filter by milestone (slug or UUID)
        #[arg(short, long)]
        milestone: Option<String>,
        /// Filter by any field (e.g. -f "effort<=3")
        #[arg(short = 'f', long = "filter")]
        filter: Vec<String>,
        /// Sort by any field (prefix with - for descending)
        #[arg(short = 'S', long = "sort")]
        sort: Option<String>,
        /// Comma-separated columns to display (default: slug,status,title,blocked-by,branch)
        #[arg(short = 'c', long = "columns", value_delimiter = ',')]
        columns: Vec<String>,
    },
    /// Show tickets waiting on dependencies
    Blocked {
        /// Filter by milestone (slug or UUID)
        #[arg(short, long)]
        milestone: Option<String>,
        /// Filter by any field (e.g. -f "effort<=3")
        #[arg(short = 'f', long = "filter")]
        filter: Vec<String>,
        /// Sort by any field (prefix with - for descending)
        #[arg(short = 'S', long = "sort")]
        sort: Option<String>,
        /// Comma-separated columns to display (default: slug,status,title,waiting-on,branch)
        #[arg(short = 'c', long = "columns", value_delimiter = ',')]
        columns: Vec<String>,
    },
    /// Any status name works as a shortcut (e.g. `done`, `todo`, `in-progress`).
    /// This catches all unrecognized subcommands and treats them as --status values.
    /// Place flags before the status name: `ticketry list --milestone m1 done`.
    #[command(external_subcommand)]
    Status(Vec<String>),
}

/// List tickets with optional filtering.
///
/// Any status name can be used as a shortcut subcommand:
///   ticketry list done          (same as --status done)
///   ticketry list in-progress   (same as --status in-progress)
///
/// Place flags before the status name when combining:
///   ticketry list -c slug,title done
#[derive(Args)]
pub struct ListArgs {
    /// Search query (matched against title and description)
    #[arg(short = 'q', long = "query")]
    pub query: Option<String>,

    /// Filter by status.  You can also use the status name directly as a
    /// subcommand (e.g. `ticketry list done`).
    #[arg(short, long)]
    pub status: Option<String>,

    /// Filter by assignee
    #[arg(short, long)]
    pub assignee: Option<String>,

    /// Filter by milestone ID
    #[arg(short, long)]
    pub milestone: Option<String>,

    /// Filter by label
    #[arg(short, long)]
    pub label: Option<String>,

    /// Filter by any field (e.g. -f "status=todo" -f "effort<=3")
    #[arg(short = 'f', long = "filter")]
    pub filter: Vec<String>,

    /// Sort by any field (prefix with - for descending, e.g. --sort priority or --sort -effort)
    #[arg(short = 'S', long = "sort")]
    pub sort: Option<String>,

    /// Show only milestones
    #[arg(long)]
    pub milestones_only: bool,

    /// Show only tickets (not milestones)
    #[arg(long)]
    pub tickets_only: bool,

    /// Comma-separated columns to display (default: slug,status,title,assignee,priority,branch)
    #[arg(short = 'c', long = "columns", value_delimiter = ',')]
    pub columns: Vec<String>,

    /// Emit a JSON array of ticket records on stdout instead of a table.
    #[arg(long)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Option<ListCommand>,
}

pub fn run(mut args: ListArgs) -> Result<()> {
    // If the user ran e.g. `ticketry list done`, treat the first
    // unrecognised token as a --status value.
    if let Some(ListCommand::Status(ref raw)) = args.command {
        if raw.is_empty() {
            anyhow::bail!("Expected a status name, e.g. `ticketry list done`");
        }
        args.status = Some(raw[0].clone());
        args.command = None;
    }

    let parent = SharedListArgs {
        milestone: args.milestone.clone(),
        filter: args.filter.clone(),
        sort: args.sort.clone(),
        columns: args.columns.clone(),
    };
    let json = args.json;

    match args.command {
        Some(ListCommand::Next {
            milestone,
            filter,
            sort,
            columns,
        }) => {
            let shared = SharedListArgs {
                milestone,
                filter,
                sort,
                columns,
            }
            .inheriting_from(parent);
            run_next(shared, json)
        }
        Some(ListCommand::Blocked {
            milestone,
            filter,
            sort,
            columns,
        }) => {
            let shared = SharedListArgs {
                milestone,
                filter,
                sort,
                columns,
            }
            .inheriting_from(parent);
            run_blocked(shared, json)
        }
        Some(ListCommand::Status(_)) => unreachable!(),
        None => run_list(args),
    }
}

/// The filtering/presentation flags shared by `list`, `list next`, and `list blocked`.
struct SharedListArgs {
    milestone: Option<String>,
    filter: Vec<String>,
    sort: Option<String>,
    columns: Vec<String>,
}

impl SharedListArgs {
    /// Flags placed before `next`/`blocked` parse on ListArgs; inherit them when the
    /// subcommand did not receive its own value (e.g. `ticketry list -c path,slug next`).
    fn inheriting_from(self, parent: Self) -> Self {
        Self {
            milestone: self.milestone.or(parent.milestone),
            filter: if self.filter.is_empty() {
                parent.filter
            } else {
                self.filter
            },
            sort: self.sort.or(parent.sort),
            columns: if self.columns.is_empty() {
                parent.columns
            } else {
                self.columns
            },
        }
    }
}

// ── Regular list ─────────────────────────────────────────────────────────────

fn run_list(args: ListArgs) -> Result<()> {
    let (repo_root, _, db, branch) = super::open_db()?;

    let milestone_id = resolve_milestone(&db, &branch, args.milestone.as_deref())?;

    let is_milestone = if args.milestones_only {
        Some(true)
    } else if args.tickets_only {
        Some(false)
    } else {
        None
    };

    let field_filters = parse_filters(&args.filter)?;
    validate_field_filters(&db, &field_filters)?;
    let sort_by = args.sort.as_deref().map(SortSpec::parse);

    let query_text = args.query.clone();

    let filter = TicketFilter {
        status: args.status,
        assignee: args.assignee,
        milestone_id,
        label: args.label,
        is_milestone,
        search_query: args.query,
        field_filters,
        sort_by,
        ..Default::default()
    };

    let mut tickets = db.query_tickets(&filter)?;
    ticketry_core::git::retain_live_branch_tickets(&mut tickets, &repo_root, &branch);
    dedup_by_branch(&mut tickets, &branch);

    if args.json {
        return print_tickets_json(&tickets, &repo_root);
    }

    if tickets.is_empty() {
        if let Some(q) = query_text {
            println!("No tickets matching '{q}'.");
        } else {
            println!("No tickets found.");
        }
        return Ok(());
    }

    let other_count = tickets.iter().filter(|t| t.branch != branch).count();

    let columns = if args.columns.is_empty() {
        vec![
            "slug".to_string(),
            "status".to_string(),
            "title".to_string(),
            "assignee".to_string(),
            "priority".to_string(),
            "branch".to_string(),
        ]
    } else {
        args.columns
    };

    let slug_display = db.get_slug_display(&branch)?;
    let table = build_table(&tickets, &columns, &slug_display, &repo_root, &branch);

    println!("{table}");
    let on_current = tickets.len() - other_count;
    if other_count > 0 {
        println!(
            "  {} ticket{} on {}, {} from other branches",
            on_current,
            if on_current == 1 { "" } else { "s" },
            branch.cyan(),
            other_count,
        );
        println!(
            "  {} = ticket only on another branch, not on {}",
            "⬡".yellow(),
            branch.cyan()
        );
    } else {
        println!(
            "  {} ticket{} on {}",
            tickets.len(),
            if tickets.len() == 1 { "" } else { "s" },
            branch.cyan()
        );
    }
    Ok(())
}

// ── Next (unblocked) ─────────────────────────────────────────────────────────

fn run_next(shared: SharedListArgs, json: bool) -> Result<()> {
    let SharedListArgs {
        milestone,
        filter,
        sort,
        columns,
    } = shared;
    let (repo_root, config, db, branch) = super::open_db()?;
    let milestone_id = resolve_milestone(&db, &branch, milestone.as_deref())?;
    let field_filters = parse_filters(&filter)?;
    validate_field_filters(&db, &field_filters)?;
    let sort_by = sort.as_deref().map(SortSpec::parse);

    let mut tickets = db.query_unblocked(
        milestone_id.as_deref(),
        &field_filters,
        sort_by.as_ref(),
        &config,
    )?;
    ticketry_core::git::retain_live_branch_tickets(&mut tickets, &repo_root, &branch);
    dedup_by_branch(&mut tickets, &branch);

    if json {
        return print_tickets_json(&tickets, &repo_root);
    }

    let slug_display = db.get_slug_display(&branch)?;

    if tickets.is_empty() {
        let scope = if milestone_id.is_some() {
            " in that milestone"
        } else {
            ""
        };
        println!("No unblocked tickets{scope}.");
        return Ok(());
    }

    let other_count = tickets.iter().filter(|t| t.branch != branch).count();

    let columns = if columns.is_empty() {
        vec![
            "slug".to_string(),
            "status".to_string(),
            "title".to_string(),
            "blocked-by".to_string(),
            "branch".to_string(),
        ]
    } else {
        columns
    };

    let table = build_table(&tickets, &columns, &slug_display, &repo_root, &branch);

    println!("{table}");
    let on_current = tickets.len() - other_count;
    if other_count > 0 {
        println!(
            "  {} unblocked ticket{} on {}, {} from other branches",
            on_current,
            if on_current == 1 { "" } else { "s" },
            branch.cyan(),
            other_count,
        );
        println!(
            "  {} = ticket only on another branch, not on {}",
            "⬡".yellow(),
            branch.cyan()
        );
    } else {
        println!(
            "  {} unblocked ticket{} on {}",
            tickets.len(),
            if tickets.len() == 1 { "" } else { "s" },
            branch.cyan()
        );
    }
    Ok(())
}

// ── Blocked ──────────────────────────────────────────────────────────────────

fn run_blocked(shared: SharedListArgs, json: bool) -> Result<()> {
    let SharedListArgs {
        milestone,
        filter,
        sort,
        columns,
    } = shared;
    let (repo_root, config, db, branch) = super::open_db()?;
    let milestone_id = resolve_milestone(&db, &branch, milestone.as_deref())?;
    let field_filters = parse_filters(&filter)?;
    validate_field_filters(&db, &field_filters)?;
    let sort_by = sort.as_deref().map(SortSpec::parse);

    let mut tickets = db.query_blocked(
        milestone_id.as_deref(),
        &field_filters,
        sort_by.as_ref(),
        &config,
    )?;
    ticketry_core::git::retain_live_branch_tickets(&mut tickets, &repo_root, &branch);
    dedup_by_branch(&mut tickets, &branch);

    if json {
        return print_tickets_json(&tickets, &repo_root);
    }

    let slug_display = db.get_slug_display(&branch)?;

    if tickets.is_empty() {
        let scope = if milestone_id.is_some() {
            " in that milestone"
        } else {
            ""
        };
        println!("No blocked tickets{scope}.");
        return Ok(());
    }

    let other_count = tickets.iter().filter(|t| t.branch != branch).count();

    let columns = if columns.is_empty() {
        vec![
            "slug".to_string(),
            "status".to_string(),
            "title".to_string(),
            "waiting-on".to_string(),
            "branch".to_string(),
        ]
    } else {
        columns
    };

    let table = build_table(&tickets, &columns, &slug_display, &repo_root, &branch);

    println!("{table}");
    let on_current = tickets.len() - other_count;
    if other_count > 0 {
        println!(
            "  {} blocked ticket{} on {}, {} from other branches",
            on_current,
            if on_current == 1 { "" } else { "s" },
            branch.cyan(),
            other_count,
        );
        println!(
            "  {} = ticket only on another branch, not on {}",
            "⬡".yellow(),
            branch.cyan()
        );
    } else {
        println!(
            "  {} blocked ticket{} on {}",
            tickets.len(),
            if tickets.len() == 1 { "" } else { "s" },
            branch.cyan()
        );
    }
    Ok(())
}

// ── JSON output ──────────────────────────────────────────────────────────────

/// Emit a JSON array of ticket records on stdout. Each record carries the full
/// serialized ticket plus normalized `path` (repo-relative) and `full_path`
/// (absolute) fields, matching the MCP `list_tickets` shape.
fn print_tickets_json(
    tickets: &[ticketry_core::Ticket],
    repo_root: &std::path::Path,
) -> Result<()> {
    let arr: Vec<serde_json::Value> = tickets
        .iter()
        .map(|t| super::ticket_json(t, repo_root))
        .collect();
    println!("{}", serde_json::to_string_pretty(&arr)?);
    Ok(())
}

// ── Table builder ────────────────────────────────────────────────────────────

/// Build a comfy_table::Table from tickets and column specs.
fn build_table(
    tickets: &[ticketry_core::Ticket],
    columns: &[String],
    slug_display: &SlugDisplay,
    repo_root: &std::path::Path,
    branch: &str,
) -> Table {
    let mut table = Table::new();
    table.load_preset(UTF8_BORDERS_ONLY);

    // Headers: capitalize custom column names
    let headers: Vec<Cell> = columns
        .iter()
        .map(|col| Cell::new(column_header(col)).fg(Color::Cyan))
        .collect();
    table.set_header(headers);

    // Constrain wide columns so the table stays compact.
    // Short columns (status, assignee, etc.) auto-size to content, matching `fix` behavior.
    for (i, col_name) in columns.iter().enumerate() {
        if let Some(max_w) = max_column_width(col_name) {
            if let Some(col) = table.column_mut(i) {
                col.set_constraint(ColumnConstraint::UpperBoundary(Width::Fixed(max_w)));
            }
        }
    }

    for t in tickets {
        let row: Vec<Cell> = columns
            .iter()
            .map(|col| resolve_cell(t, col, slug_display, repo_root, branch))
            .collect();
        table.add_row(row);
    }

    table
}

/// Return a maximum width for columns that tend to have long content.
/// Columns without a max will auto-size to content (like `fix`).
fn max_column_width(col: &str) -> Option<u16> {
    match col {
        "title" => Some(56),
        "full_path" => Some(64),
        "path" => Some(48),
        "blocked-by" | "blocked_by" | "waiting-on" => Some(32),
        "branch" => Some(28),
        _ => None,
    }
}

/// Map a column name to a display header (e.g. "preferred-model" → "PREFERRED MODEL").
fn column_header(col: &str) -> String {
    match col {
        "slug" => "SLUG".to_string(),
        "status" => "STATUS".to_string(),
        "title" => "TITLE".to_string(),
        "assignee" => "ASSIGNEE".to_string(),
        "priority" => "PRIORITY".to_string(),
        "branch" => "BRANCH".to_string(),
        "blocked-by" | "blocked_by" => "BLOCKED BY".to_string(),
        "waiting-on" => "WAITING ON".to_string(),
        "path" => "PATH".to_string(),
        "full_path" => "FULL PATH".to_string(),
        _ => col.replace('-', " ").to_uppercase(),
    }
}

/// Resolve a single cell for a ticket and column name.
fn resolve_cell(
    t: &ticketry_core::Ticket,
    col: &str,
    slug_display: &SlugDisplay,
    repo_root: &std::path::Path,
    branch: &str,
) -> Cell {
    match col {
        "slug" => Cell::new(id_cell(t)),
        "status" => Cell::new(status_colored(&t.status)),
        "title" => Cell::new(&t.title),
        "assignee" => Cell::new(t.assignee.as_deref().unwrap_or("-")),
        "priority" => Cell::new(
            t.priority
                .as_ref()
                .map(|p| p.to_string())
                .unwrap_or_else(|| "-".into()),
        ),
        "branch" => {
            if t.branch == branch {
                Cell::new(&t.branch)
            } else {
                let info = foreign_branch_label(repo_root, t);
                Cell::new(format!("{} ⬡", info)).fg(Color::Yellow)
            }
        }
        "blocked-by" | "blocked_by" => {
            if t.depends_on.is_empty() {
                Cell::new("-")
            } else {
                let text = t
                    .depends_on
                    .iter()
                    .map(|d| format!("{} ✓", slug_display.resolve(d)))
                    .collect::<Vec<_>>()
                    .join(", ");
                Cell::new(text.dimmed())
            }
        }
        "waiting-on" => {
            if t.status == "blocked" && t.depends_on.is_empty() {
                Cell::new("explicitly blocked".red())
            } else if t.depends_on.is_empty() {
                Cell::new("-")
            } else {
                let text = t
                    .depends_on
                    .iter()
                    .map(|d| slug_display.resolve(d))
                    .collect::<Vec<_>>()
                    .join(", ");
                Cell::new(text.red())
            }
        }
        "ticket-type" | "ticket_type" => Cell::new(t.ticket_type.as_deref().unwrap_or("-")),
        "path" => Cell::new(ticketry_core::relative(repo_root, &t.path)),
        "full_path" => Cell::new(ticketry_core::absolute(&t.path)),
        _ => {
            // Custom YAML frontmatter field
            let value = t
                .extra
                .get(col)
                .map(|v| match v {
                    serde_yaml::Value::String(s) => s.clone(),
                    serde_yaml::Value::Number(n) => n.to_string(),
                    serde_yaml::Value::Bool(b) => b.to_string(),
                    other => format!("{:?}", other),
                })
                .unwrap_or_else(|| "-".to_string());
            Cell::new(value)
        }
    }
}

// ── Helpers ──────────────────────────────────────────────────────────────────

/// Resolve a `-m`/`--milestone` reference (slug or UUID) to a milestone UUID.
///
/// task-128: an unresolvable reference must fail loudly. Previously this returned
/// `Ok(None)` for an unknown ref, which the callers interpret as "no milestone
/// filter" — silently listing every ticket instead of erroring. Try the slug
/// first, then fall back to treating the ref as a milestone UUID; bail with an
/// actionable message naming the reference if neither resolves.
fn resolve_milestone(
    db: &ticketry_core::Database,
    branch: &str,
    ms: Option<&str>,
) -> Result<Option<String>> {
    match ms {
        Some(ms) => match db.resolve_milestone_slug(branch, ms)? {
            Some(uuid) => Ok(Some(uuid)),
            None => match db.get_ticket(ms, branch) {
                Ok(t) if t.is_milestone => Ok(Some(t.id)),
                Ok(_) => anyhow::bail!("'{}' is not a milestone", ms),
                Err(_) => anyhow::bail!("Milestone '{}' not found", ms),
            },
        },
        None => Ok(None),
    }
}

fn parse_filters(raw: &[String]) -> Result<Vec<FieldFilter>> {
    raw.iter()
        .map(|e| FieldFilter::parse(e))
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| anyhow::anyhow!("{}", e))
}

/// task-124: relational concepts that have a dedicated CLI flag. Filtering these
/// via `-f` silently matches nothing (they are not custom YAML fields), so we
/// point the caller at the right flag instead.
fn relational_flag_hint(key: &str) -> Option<&'static str> {
    match key {
        "milestone" | "milestones" => Some("-m"),
        "label" | "labels" => Some("-l"),
        _ => None,
    }
}

/// task-124: validate `-f key=value` keys before running the query so that a
/// mistyped or relational key fails loudly instead of returning a silent-empty
/// result (indistinguishable from "genuinely no matches").
///
/// A key is accepted when it is a core column (`FieldFilter::is_core`) or a
/// custom YAML field present on at least one indexed ticket. A relational key
/// with a dedicated flag (e.g. `milestone` → `-m`) suggests that flag; any other
/// unknown key is rejected with the list of known custom fields.
fn validate_field_filters(db: &ticketry_core::Database, filters: &[FieldFilter]) -> Result<()> {
    // Only scan the index when at least one filter needs a custom-field lookup.
    let needs_custom = filters
        .iter()
        .any(|f| !f.is_core() && relational_flag_hint(&f.key).is_none());

    let known: std::collections::BTreeSet<String> = if needs_custom {
        db.query_tickets(&TicketFilter::default())?
            .iter()
            .flat_map(|t| t.extra.keys().cloned())
            .collect()
    } else {
        std::collections::BTreeSet::new()
    };

    for f in filters {
        if f.is_core() {
            continue;
        }
        if let Some(flag) = relational_flag_hint(&f.key) {
            anyhow::bail!("'{}' is a relation; filter with {} instead", f.key, flag);
        }
        if !known.contains(&f.key) {
            if known.is_empty() {
                anyhow::bail!(
                    "Unknown filter field '{}'. No custom fields found on any ticket.",
                    f.key
                );
            }
            let list = known.iter().cloned().collect::<Vec<_>>().join(", ");
            anyhow::bail!(
                "Unknown filter field '{}'. Known custom fields: {}",
                f.key,
                list
            );
        }
    }
    Ok(())
}

pub fn id_cell(t: &ticketry_core::Ticket) -> String {
    if t.is_milestone {
        format!("◆ {}", t.slug)
    } else if t.parent_id.is_some() {
        format!("  └ {}", t.slug)
    } else {
        t.slug.clone()
    }
}

/// Deduplicate tickets by ID: keep the current-branch copy, collapse other-branch
/// copies into a single entry marked with the first non-current branch found.
///
/// Implemented as a keyed map (id -> best copy, preferring the current branch)
/// built in one pass, rather than removing items in-place — in-place removal
/// shifts every index stored for ids seen earlier in the vec, and only the
/// entry for the id being processed gets its cached index patched, so stale
/// indices can point at the wrong ticket after a removal (dropping the
/// current-branch copy and keeping a stale foreign copy).
pub fn dedup_by_branch(tickets: &mut Vec<ticketry_core::Ticket>, current_branch: &str) {
    let mut best: std::collections::HashMap<String, ticketry_core::Ticket> =
        std::collections::HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for t in tickets.drain(..) {
        match best.entry(t.id.clone()) {
            std::collections::hash_map::Entry::Vacant(e) => {
                order.push(e.key().clone());
                e.insert(t);
            }
            std::collections::hash_map::Entry::Occupied(mut e) => {
                let existing_is_current = e.get().branch == current_branch;
                let incoming_is_current = t.branch == current_branch;
                if incoming_is_current && !existing_is_current {
                    e.insert(t);
                }
                // Otherwise keep the existing entry: it's already the
                // current-branch copy, or neither copy is current so the
                // first one seen wins.
            }
        }
    }

    tickets.extend(order.into_iter().map(|id| best.remove(&id).unwrap()));
}

pub fn status_colored(status: &str) -> colored::ColoredString {
    match status {
        "done" => status.green(),
        "in-progress" => status.yellow(),
        "blocked" => status.red(),
        _ => status.normal(),
    }
}

/// Build a branch label for a ticket from another branch: includes author
/// and short commit hash from the most recent commit touching the ticket.
fn foreign_branch_label(repo_root: &std::path::Path, t: &ticketry_core::Ticket) -> String {
    let rel_path = ticketry_core::relative(repo_root, &t.path);
    let label = ticketry_core::git::last_commit_info(repo_root, &t.branch, &rel_path)
        .ok()
        .flatten()
        .map(|(hash, author)| format!("{} ({}, {})", t.branch, author, hash))
        .unwrap_or_else(|| t.branch.clone());
    label
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, HashSet};
    use ticketry_core::db::SlugDisplay;
    use ticketry_core::Ticket;

    fn mk_ticket(id: &str, slug: &str, branch: &str, status: &str) -> Ticket {
        Ticket {
            id: id.to_string(),
            slug: slug.to_string(),
            status: status.to_string(),
            parent_id: None,
            is_milestone: false,
            title: "Test ticket".to_string(),
            assignee: None,
            labels: vec![],
            milestones: vec![],
            relations: BTreeMap::new(),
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
            extra: BTreeMap::new(),
            path: std::path::PathBuf::from(format!("/tmp/{slug}.task.md")),
            branch: branch.to_string(),
            description: String::new(),
        }
    }

    fn slug_display(map: &[(&str, &str)]) -> SlugDisplay {
        SlugDisplay {
            map: map
                .iter()
                .map(|(id, slug)| (id.to_string(), slug.to_string()))
                .collect(),
            collisions: HashSet::new(),
        }
    }

    #[test]
    fn id_cell_milestone_and_child_prefixes() {
        let mut t = mk_ticket("uuid-1", "task-1", "main", "todo");
        assert_eq!(id_cell(&t), "task-1");

        t.is_milestone = true;
        assert_eq!(id_cell(&t), "◆ task-1");

        t.is_milestone = false;
        t.parent_id = Some("parent".to_string());
        assert_eq!(id_cell(&t), "  └ task-1");
    }

    #[test]
    fn column_header_maps_known_columns() {
        assert_eq!(column_header("slug"), "SLUG");
        assert_eq!(column_header("path"), "PATH");
        assert_eq!(column_header("full_path"), "FULL PATH");
        assert_eq!(column_header("blocked-by"), "BLOCKED BY");
        assert_eq!(column_header("preferred-model"), "PREFERRED MODEL");
    }

    #[test]
    fn max_column_width_limits_long_columns() {
        assert_eq!(max_column_width("title"), Some(56));
        assert_eq!(max_column_width("path"), Some(48));
        assert_eq!(max_column_width("full_path"), Some(64));
        assert_eq!(max_column_width("slug"), None);
    }

    #[test]
    fn resolve_cell_path_shows_relative_path() {
        let mut t = mk_ticket("uuid-1", "task-1", "main", "todo");
        t.path = std::path::PathBuf::from("/repo/work/task-1.task.md");
        let sd = slug_display(&[("uuid-1", "task-1")]);
        let cell = resolve_cell(&t, "path", &sd, std::path::Path::new("/repo"), "main");
        assert_eq!(cell.content(), "work/task-1.task.md");
    }

    #[test]
    fn resolve_cell_full_path_shows_absolute_path() {
        let mut t = mk_ticket("uuid-1", "task-1", "main", "todo");
        t.path = std::path::PathBuf::from("/repo/work/task-1.task.md");
        let sd = slug_display(&[("uuid-1", "task-1")]);
        let cell = resolve_cell(&t, "full_path", &sd, std::path::Path::new("/repo"), "main");
        assert_eq!(cell.content(), "/repo/work/task-1.task.md");
    }

    #[test]
    fn resolve_cell_custom_extra_field() {
        let mut t = mk_ticket("uuid-1", "task-1", "main", "todo");
        t.extra.insert(
            "preferred-model".to_string(),
            serde_yaml::Value::String("opus".to_string()),
        );
        let sd = slug_display(&[("uuid-1", "task-1")]);
        let cell = resolve_cell(
            &t,
            "preferred-model",
            &sd,
            std::path::Path::new("/tmp"),
            "main",
        );
        assert_eq!(cell.content(), "opus");
    }

    #[test]
    fn resolve_cell_waiting_on_blocked_status_without_deps() {
        let mut t = mk_ticket("uuid-1", "task-1", "main", "blocked");
        let sd = slug_display(&[("uuid-1", "task-1")]);
        let cell = resolve_cell(&t, "waiting-on", &sd, std::path::Path::new("/tmp"), "main");
        assert!(cell.content().contains("explicitly blocked"));

        t.status = "todo".to_string();
        let cell = resolve_cell(&t, "waiting-on", &sd, std::path::Path::new("/tmp"), "main");
        assert_eq!(cell.content(), "-");
    }

    #[test]
    fn resolve_cell_blocked_by_resolves_slug() {
        let mut t = mk_ticket("uuid-1", "task-1", "main", "todo");
        t.depends_on = vec!["uuid-blocker".to_string()];
        let sd = slug_display(&[("uuid-blocker", "task-blocker")]);
        let cell = resolve_cell(&t, "blocked-by", &sd, std::path::Path::new("/tmp"), "main");
        assert!(cell.content().contains("task-blocker"));
    }

    #[test]
    fn inherit_subcommand_args_uses_parent_columns() {
        let shared = SharedListArgs {
            milestone: None,
            filter: vec![],
            sort: None,
            columns: vec![],
        }
        .inheriting_from(SharedListArgs {
            milestone: None,
            filter: vec!["effort<=3".to_string()],
            sort: Some("priority".to_string()),
            columns: vec!["path".to_string(), "slug".to_string()],
        });
        assert_eq!(shared.columns, vec!["path", "slug"]);
        assert_eq!(shared.filter, vec!["effort<=3"]);
        assert_eq!(shared.sort.as_deref(), Some("priority"));
    }

    #[test]
    fn inherit_subcommand_args_prefers_subcommand_values() {
        let shared = SharedListArgs {
            milestone: None,
            filter: vec!["status=todo".to_string()],
            sort: Some("title".to_string()),
            columns: vec!["slug".to_string()],
        }
        .inheriting_from(SharedListArgs {
            milestone: Some("m1".to_string()),
            filter: vec!["effort<=3".to_string()],
            sort: Some("priority".to_string()),
            columns: vec!["path".to_string()],
        });
        assert_eq!(shared.columns, vec!["slug"]);
        assert_eq!(shared.filter, vec!["status=todo"]);
        assert_eq!(shared.sort.as_deref(), Some("title"));
        assert_eq!(shared.milestone.as_deref(), Some("m1"));
    }

    #[test]
    fn dedup_by_branch_keeps_current_branch_copy() {
        let mut tickets = vec![
            mk_ticket("uuid-1", "task-1", "feature", "todo"),
            mk_ticket("uuid-1", "task-1", "main", "done"),
        ];
        dedup_by_branch(&mut tickets, "main");
        assert_eq!(tickets.len(), 1);
        assert_eq!(tickets[0].branch, "main");
        assert_eq!(tickets[0].status, "done");
    }

    /// Regression test for task-176: interleaved foreign/current-branch
    /// duplicates must not lose the current-branch copy. With the buggy
    /// in-place-removal implementation, input `[A@feature, B@feature,
    /// A@main, B@main]` on branch `main` returned `[B@feature, A@main]` —
    /// B's current-branch copy was dropped and the stale foreign copy of B
    /// was kept, because removing A@feature shifted every index cached in
    /// `seen` after it (including B's) without updating them.
    #[test]
    fn dedup_by_branch_keeps_both_current_branch_copies_when_interleaved() {
        let mut tickets = vec![
            mk_ticket("uuid-a", "task-a", "feature", "todo"),
            mk_ticket("uuid-b", "task-b", "feature", "todo"),
            mk_ticket("uuid-a", "task-a", "main", "done"),
            mk_ticket("uuid-b", "task-b", "main", "done"),
        ];
        dedup_by_branch(&mut tickets, "main");

        assert_eq!(tickets.len(), 2);
        for t in &tickets {
            assert_eq!(
                t.branch, "main",
                "ticket {} kept a foreign-branch copy",
                t.slug
            );
            assert_eq!(t.status, "done");
        }
        // Preserve first-occurrence ordering (by id).
        assert_eq!(tickets[0].id, "uuid-a");
        assert_eq!(tickets[1].id, "uuid-b");
    }
}
