//! Health checks that run on every CLI invocation and surface warnings through
//! the MCP server. Health checks are **never** auto-fixed — they only report.
//! Use `ticketry fix` to apply fixes interactively.

use git2;
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;

use crate::markdown::body_rule_violations;
use crate::workflow::{evaluate_rules, ProposedChange, TicketFields};
use crate::{config::Severity as ConfigSeverity, Database, Result, Ticket};

/// Severity of a health issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// A single health issue detected by a check.
#[derive(Debug, Clone, Serialize)]
pub struct HealthIssue {
    pub severity: Severity,
    /// Machine-readable code (e.g. "DB_TRACKED_IN_GIT").
    pub code: &'static str,
    /// Short human-readable title.
    pub title: String,
    /// Longer explanation and suggested fix.
    pub detail: String,
    /// Whether `ticketry fix` can resolve this automatically.
    pub fixable: bool,
}

impl HealthIssue {
    fn error(
        code: &'static str,
        title: impl Into<String>,
        detail: impl Into<String>,
        fixable: bool,
    ) -> Self {
        Self {
            severity: Severity::Error,
            code,
            title: title.into(),
            detail: detail.into(),
            fixable,
        }
    }
    fn warn(
        code: &'static str,
        title: impl Into<String>,
        detail: impl Into<String>,
        fixable: bool,
    ) -> Self {
        Self {
            severity: Severity::Warning,
            code,
            title: title.into(),
            detail: detail.into(),
            fixable,
        }
    }
    #[allow(dead_code)]
    fn info(
        code: &'static str,
        title: impl Into<String>,
        detail: impl Into<String>,
        fixable: bool,
    ) -> Self {
        Self {
            severity: Severity::Info,
            code,
            title: title.into(),
            detail: detail.into(),
            fixable,
        }
    }
}

/// Run all health checks and return any issues found.
pub fn run_checks(db: &Database, repo_root: &Path, branch: &str) -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    check_db_not_tracked(&mut issues, repo_root);
    check_gitignore(&mut issues, repo_root);
    check_stale_fetch(&mut issues, repo_root);
    check_status_conflicts(&mut issues, db, branch);
    check_depends_on_slugs(&mut issues, db, branch);
    check_reserved_extra_fields(&mut issues, db, branch);
    check_bare_ticket_refs(&mut issues, db, repo_root, branch);
    check_stale_ticket_links(&mut issues, db, repo_root, branch);
    check_workflow_rules(&mut issues, db, repo_root, branch);
    check_field_schema(&mut issues, db, repo_root, branch);
    check_hierarchy_rules(&mut issues, db, repo_root, branch);
    check_body_rules(&mut issues, db, repo_root, branch);
    check_milestone_migration(&mut issues, repo_root);
    issues
}

// ── Individual checks ────────────────────────────────────────────────────────

/// Check that `.ticketry/index.db` is not tracked by git.
fn check_db_not_tracked(issues: &mut Vec<HealthIssue>, repo_root: &Path) {
    let db_path = repo_root.join(".ticketry").join("index.db");
    // Quick check: does git ls-files know about this path?
    let output = std::process::Command::new("git")
        .args(["ls-files", "--error-unmatch"])
        .arg(&db_path)
        .current_dir(repo_root)
        .output();

    let tracked = match output {
        Ok(o) => o.status.success(),
        Err(_) => return, // git not available — skip
    };

    if tracked {
        issues.push(HealthIssue::error(
            "DB_TRACKED_IN_GIT",
            ".ticketry/index.db is tracked by git",
            "The SQLite index database should never be committed. \
             It is a local cache rebuilt from ticket files. \
             Run `ticketry fix` to untrack it.",
            true,
        ));
    }
}

/// Check that `/.ticketry/index.db` appears in `.gitignore`.
fn check_gitignore(issues: &mut Vec<HealthIssue>, repo_root: &Path) {
    let gi_path = repo_root.join(".gitignore");
    let content = match std::fs::read_to_string(&gi_path) {
        Ok(c) => c,
        Err(_) => {
            issues.push(HealthIssue::warn(
                "NO_GITIGNORE",
                "No .gitignore found",
                "Create a .gitignore and add /.ticketry/index.db to prevent the \
                 index database from being accidentally committed. \
                 Run `ticketry fix` to create one.",
                true,
            ));
            return;
        }
    };

    let has_valid_entry = content.lines().any(|l| l.trim() == "/.ticketry/index.db");

    if !has_valid_entry {
        issues.push(HealthIssue::warn(
            "GITIGNORE_MISSING_ENTRY",
            ".gitignore is missing /.ticketry/index.db",
            "Add '/.ticketry/index.db' to .gitignore so the index database \
             is not accidentally committed. Run `ticketry fix` to add it.",
            true,
        ));
    }
}

/// Duration after which the last fetch/pull is considered stale.
const STALE_FETCH_HOURS: u64 = 6;

/// Check whether `git fetch` (or `git pull`) hasn't been run recently.
/// A stale FETCH_HEAD means the local view of remote branches may be out of
/// date, which can cause false STATUS_CONFLICT warnings and missed updates.
fn check_stale_fetch(issues: &mut Vec<HealthIssue>, repo_root: &Path) {
    let fetch_head = repo_root.join(".git").join("FETCH_HEAD");
    let mtime = match std::fs::metadata(&fetch_head) {
        Ok(meta) => match meta.modified() {
            Ok(t) => t,
            Err(_) => return,
        },
        Err(_) => return, // no FETCH_HEAD yet (fresh clone, never fetched)
    };

    let elapsed = match std::time::SystemTime::now().duration_since(mtime) {
        Ok(d) => d,
        Err(_) => return, // clock skew
    };

    let hours = elapsed.as_secs() / 3600;
    if hours < STALE_FETCH_HOURS {
        return;
    }

    let detail = if hours >= 24 {
        format!(
            "The last git fetch was {} days ago. Run `git fetch --all` to update \
             your local view of remote branches. Stale branch data can cause \
             false STATUS_CONFLICT warnings and hide recent ticket changes.",
            hours / 24
        )
    } else {
        format!(
            "The last git fetch was {} hours ago (threshold: {}h). Run `git fetch --all` \
             to update your local view of remote branches.",
            hours, STALE_FETCH_HOURS
        )
    };

    issues.push(HealthIssue::warn(
        "STALE_FETCH",
        format!("Last git fetch was {} hours ago", hours),
        detail,
        false, // not auto-fixable — requires network
    ));
}

/// Check for tickets whose status differs across branches (planning conflict).
fn check_status_conflicts(issues: &mut Vec<HealthIssue>, db: &Database, current_branch: &str) {
    let divergent = match db.find_divergent_ticket_ids() {
        Ok(d) => d,
        Err(_) => return,
    };

    if divergent.is_empty() {
        return;
    }

    // Group by ticket ID and build a report.
    let mut conflict_report = String::new();
    let mut seen: HashSet<String> = HashSet::new();

    for id in &divergent {
        if !seen.insert(id.clone()) {
            continue;
        }
        if let Ok(states) = db.get_ticket_branch_states(id) {
            let current_status = states
                .iter()
                .find(|(b, _)| b == current_branch)
                .map(|(_, s)| s.as_str())
                .unwrap_or("(absent)");

            let other_states: Vec<String> = states
                .iter()
                .filter(|(b, _)| b != current_branch)
                .map(|(b, s)| format!("{b}: {s}"))
                .collect();

            if !other_states.is_empty() {
                conflict_report.push_str(&format!(
                    "  {id}: this branch = {current_status}, others = [{}]\n",
                    other_states.join(", ")
                ));
            }
        }
    }

    if !conflict_report.is_empty() {
        issues.push(HealthIssue::warn(
            "STATUS_CONFLICT",
            format!(
                "{} ticket(s) have conflicting statuses across branches",
                divergent.len()
            ),
            format!(
                "The same ticket has different statuses on different branches. \
                 This usually means two people are planning the same work \
                 independently (one implementing, one cancelling/reprioritizing). \
                 Resolve by syncing branches and choosing the correct status.\n\n{}",
                conflict_report.trim_end()
            ),
            false, // not auto-fixable — requires human decision
        ));
    }
}

/// Check for depends_on entries that use slugs instead of UUIDs.
fn check_depends_on_slugs(issues: &mut Vec<HealthIssue>, db: &Database, branch: &str) {
    let slug_entries = match db.find_slug_depends_on(branch) {
        Ok(entries) => entries,
        Err(_) => return,
    };

    if slug_entries.is_empty() {
        return;
    }

    let mut report = String::new();
    for (ticket_id, dep_slug) in &slug_entries {
        report.push_str(&format!(
            "  {} depends on '{}' (slug, should be UUID)\n",
            ticket_id, dep_slug
        ));
    }

    issues.push(HealthIssue::warn(
        "DEPENDS_ON_SLUGS",
        format!(
            "{} depends_on reference(s) use slugs instead of UUIDs",
            slug_entries.len()
        ),
        format!(
            "Some tickets reference dependencies by slug instead of UUID. \
             Slugs can collide across branches; UUIDs are canonical. \
             Run `ticketry fix` to normalize them.\n\n{}",
            report.trim_end()
        ),
        true,
    ));
}

/// YAML frontmatter field names that are inferred by ticketry (e.g. branch
/// comes from git, author from commit history). Putting these in YAML is
/// misleading since the value will be ignored in favor of the inferred one.
const RESERVED_EXTRA_FIELDS: &[&str] = &["branch", "author"];

/// Warn when tickets have YAML frontmatter fields whose names collide with
/// values that ticketry infers from context (git branch, commit author, etc.).
/// These fields end up in `extra` but are never used — ticketry always uses
/// the inferred value instead.
fn check_reserved_extra_fields(issues: &mut Vec<HealthIssue>, db: &Database, branch: &str) {
    let tickets = match db.query_tickets(&crate::TicketFilter {
        branch: Some(branch.to_string()),
        ..Default::default()
    }) {
        Ok(t) => t,
        Err(_) => return,
    };

    let mut violations: Vec<(String, String)> = Vec::new();
    for t in &tickets {
        for field in RESERVED_EXTRA_FIELDS {
            if t.extra.contains_key(*field) {
                violations.push((t.slug.clone(), field.to_string()));
            }
        }
    }

    if violations.is_empty() {
        return;
    }

    let mut report = String::new();
    for (slug, field) in &violations {
        report.push_str(&format!(
            "  {slug}: '{field}' is inferred, remove from YAML\n"
        ));
    }

    issues.push(HealthIssue::warn(
        "RESERVED_EXTRA_FIELD",
        format!("{} ticket(s) have reserved field names in YAML frontmatter", violations.len()),
        format!(
            "These field names are inferred by ticketry from context and should not \
             appear in YAML frontmatter. The YAML value is ignored.\n\n{}\n             Remove these fields manually from the ticket files.",
            report.trim_end()
        ),
        false, // not auto-fixable — user must decide to remove
    ));
}

/// Check for bare ticket references (slugs/UUIDs) in markdown files that
/// should be converted to clickable markdown links.
fn check_bare_ticket_refs(
    issues: &mut Vec<HealthIssue>,
    db: &Database,
    repo_root: &Path,
    branch: &str,
) {
    let index = match crate::reference::TicketIndex::from_db(db, repo_root, branch) {
        Ok(i) => i,
        Err(_) => return,
    };

    if index.slug_to_path.is_empty() && index.id_to_path.is_empty() {
        return;
    }

    let mut total_bare = 0usize;
    let mut affected_files: Vec<String> = Vec::new();

    let md_files = match crate::reference::scan_markdown_files(repo_root) {
        Ok(f) => f,
        Err(_) => return,
    };

    for abs_path in &md_files {
        let rel_path = match abs_path.strip_prefix(repo_root) {
            Ok(p) => p,
            Err(_) => continue,
        };
        let content = match std::fs::read_to_string(abs_path) {
            Ok(c) => c,
            Err(_) => continue,
        };
        let result = crate::reference::normalize_file(&content, &index, rel_path);
        if result.bare_refs_fixed > 0 {
            total_bare += result.bare_refs_fixed;
            affected_files.push(rel_path.to_string_lossy().to_string());
        }
    }

    if total_bare == 0 {
        return;
    }

    let mut detail = format!(
        "Found {total_bare} bare ticket reference(s) in {} markdown file(s).\n\n",
        affected_files.len()
    );
    for f in &affected_files {
        detail.push_str(&format!("  {f}\n"));
    }
    detail.push_str("\nRun `ticketry fix` to convert bare references to markdown links.");

    issues.push(HealthIssue::warn(
        "BARE_TICKET_REFS",
        format!(
            "{total_bare} bare ticket reference(s) in {} file(s)",
            affected_files.len()
        ),
        detail,
        true,
    ));
}

/// Check for stale markdown links where the target ticket file has been
/// moved or renamed.
fn check_stale_ticket_links(
    issues: &mut Vec<HealthIssue>,
    db: &Database,
    repo_root: &Path,
    branch: &str,
) {
    let index = match crate::reference::TicketIndex::from_db(db, repo_root, branch) {
        Ok(i) => i,
        Err(_) => return,
    };

    if index.slug_to_path.is_empty() && index.id_to_path.is_empty() {
        return;
    }

    let mut total_stale = 0usize;
    let mut affected_files: Vec<String> = Vec::new();

    let md_files = match crate::reference::scan_markdown_files(repo_root) {
        Ok(f) => f,
        Err(_) => return,
    };

    for abs_path in &md_files {
        let rel_path = match abs_path.strip_prefix(repo_root) {
            Ok(p) => p,
            Err(_) => continue,
        };
        let content = match std::fs::read_to_string(abs_path) {
            Ok(c) => c,
            Err(_) => continue,
        };
        let result = crate::reference::normalize_file(&content, &index, rel_path);
        if result.stale_links_fixed > 0 {
            total_stale += result.stale_links_fixed;
            affected_files.push(rel_path.to_string_lossy().to_string());
        }
    }

    if total_stale == 0 {
        return;
    }

    let mut detail = format!(
        "Found {total_stale} stale ticket link(s) in {} markdown file(s).\n\n",
        affected_files.len()
    );
    for f in &affected_files {
        detail.push_str(&format!("  {f}\n"));
    }
    detail.push_str("\nRun `ticketry fix` to update stale links to the correct paths.");

    issues.push(HealthIssue::warn(
        "STALE_TICKET_LINKS",
        format!(
            "{total_stale} stale ticket link(s) in {} file(s)",
            affected_files.len()
        ),
        detail,
        true,
    ));
}

// ── Workflow-rule violations ─────────────────────────────────────────────────

/// Project a ticket's DB-indexed fields into a [`TicketFields`] map suitable
/// for [`evaluate_rules`].
///
/// Core typed fields are inserted explicitly. Arbitrary extra fields are
/// converted from `serde_yaml::Value` (as returned by the DB layer) to
/// `serde_json::Value` via a serde round-trip. This is local to health.rs so
/// the sibling task-81 CLI projection (in a parallel worktree) can live in its
/// own location without merge conflicts.
fn ticket_fields_from_db(ticket: &Ticket) -> TicketFields {
    let mut fields: TicketFields = std::collections::BTreeMap::new();

    // Core typed fields.
    fields.insert(
        "status".to_string(),
        serde_json::Value::String(ticket.status.clone()),
    );
    if let Some(ref assignee) = ticket.assignee {
        fields.insert(
            "assignee".to_string(),
            serde_json::Value::String(assignee.clone()),
        );
    }
    if let Some(ref priority) = ticket.priority {
        fields.insert(
            "priority".to_string(),
            serde_json::Value::String(priority.to_string()),
        );
    }
    fields.insert(
        "title".to_string(),
        serde_json::Value::String(ticket.title.clone()),
    );
    if let Some(ref tt) = ticket.ticket_type {
        fields.insert(
            "ticket_type".to_string(),
            serde_json::Value::String(tt.clone()),
        );
    }
    if let Some(ref plan) = ticket.plan {
        fields.insert("plan".to_string(), serde_json::Value::String(plan.clone()));
    }
    if let Some(ref fs) = ticket.final_summary {
        fields.insert(
            "final_summary".to_string(),
            serde_json::Value::String(fs.clone()),
        );
    }
    fields.insert(
        "is_milestone".to_string(),
        serde_json::Value::Bool(ticket.is_milestone),
    );
    if !ticket.labels.is_empty() {
        fields.insert(
            "labels".to_string(),
            serde_json::Value::Array(
                ticket
                    .labels
                    .iter()
                    .map(|l| serde_json::Value::String(l.clone()))
                    .collect(),
            ),
        );
    }
    fields.insert(
        "created_at".to_string(),
        serde_json::Value::String(ticket.created_at.to_rfc3339()),
    );
    fields.insert(
        "updated_at".to_string(),
        serde_json::Value::String(ticket.updated_at.to_rfc3339()),
    );

    // Arbitrary extra fields: serde_yaml::Value → serde_json::Value.
    // The DB stores these as JSON already; the round-trip is cheap and lossless
    // for all scalar types that workflow rules can inspect.
    for (key, yaml_val) in &ticket.extra {
        if let Ok(json_val) = serde_json::to_value(yaml_val) {
            if json_val != serde_json::Value::Null {
                fields.insert(key.clone(), json_val);
            }
        }
    }

    fields
}

/// Check each ticket's current state against all workflow rules whose
/// `on_transition_to` matches the ticket's current status.
///
/// This catches violations that entered the repo via direct file edits, git
/// merges, or external tools (e.g. a PR tool setting `pr_merged: true` after
/// the ticket was already cancelled). Unlike the pre-write guard in task-81,
/// this is a post-hoc audit that surfaces drift as health issues.
///
/// Performance: uses DB-indexed fields only — does **not** re-read ticket files.
fn check_workflow_rules(
    issues: &mut Vec<HealthIssue>,
    db: &Database,
    repo_root: &Path,
    branch: &str,
) {
    // Load config — no workflow rules if config absent or malformed.
    let config = match crate::config::Config::load(repo_root) {
        Ok(c) => c,
        Err(_) => return,
    };
    let rules = &config.workflow.rules;
    if rules.is_empty() {
        return;
    }

    // Query all tickets on this branch from the DB (no file I/O).
    let tickets = match db.query_tickets(&crate::TicketFilter {
        branch: Some(branch.to_string()),
        ..Default::default()
    }) {
        Ok(t) => t,
        Err(_) => return,
    };

    for ticket in &tickets {
        let fields = ticket_fields_from_db(ticket);
        // Construct a self-transition so rules whose `on_transition_to` equals
        // the current status fire against the ticket's current field values.
        let change = ProposedChange::StatusTransition {
            from: ticket.status.clone(),
            to: ticket.status.clone(),
        };
        let violations = evaluate_rules(&fields, &change, rules);
        for v in violations {
            let severity = match v.severity {
                crate::config::Severity::Error => Severity::Error,
                crate::config::Severity::Warn => Severity::Warning,
            };
            let detail = format!(
                "Ticket {slug} violates workflow rule '{code}': {message}\n\n\
                 Rule code: {code}\n\
                 Current status: {status}\n\
                 Remediation: adjust the ticket's fields or status to satisfy the rule, \
                 then commit the change.",
                slug = ticket.slug,
                code = v.code,
                message = v.message,
                status = ticket.status,
            );
            issues.push(HealthIssue {
                severity,
                code: "WORKFLOW_RULE_VIOLATION",
                title: format!(
                    "{}: rule '{}' violated ({})",
                    ticket.slug, v.code, ticket.status
                ),
                detail,
                fixable: false,
            });
        }
    }
}

// ── Field schema violations (task-92) ───────────────────────────────────────

/// Check each ticket's `extra` fields against the `[[ticket_types]]` schema
/// declared in `.ticketry.toml`.
///
/// Tickets whose `ticket_type` has no matching config entry are skipped
/// (open-world assumption). Violations are always `fixable: false` — the user
/// must correct the ticket file manually.
fn check_field_schema(
    issues: &mut Vec<HealthIssue>,
    db: &Database,
    repo_root: &Path,
    branch: &str,
) {
    let config = match crate::config::Config::load(repo_root) {
        Ok(c) => c,
        Err(_) => return,
    };
    if config.ticket_types.is_empty() {
        return;
    }

    let tickets = match db.query_tickets(&crate::TicketFilter {
        branch: Some(branch.to_string()),
        ..Default::default()
    }) {
        Ok(t) => t,
        Err(_) => return,
    };

    for ticket in &tickets {
        let violations =
            crate::validation::validate_ticket_fields_with_lookup(ticket, &config.ticket_types);
        for v in violations {
            let detail = format!(
                "Ticket {slug} field schema violation: {problem}\n\n\
                 Field: {field}\n\
                 Ticket type: {ticket_type}\n\
                 Remediation: correct the '{field}' value in the ticket's YAML frontmatter.",
                slug = ticket.slug,
                problem = v.problem,
                field = v.field,
                ticket_type = ticket.ticket_type.as_deref().unwrap_or("(none)"),
            );
            issues.push(HealthIssue {
                severity: Severity::Error,
                code: "FIELD_SCHEMA_VIOLATION",
                title: format!("{}: field '{}' schema violation", ticket.slug, v.field),
                detail,
                fixable: false,
            });
        }
    }
}

// ── Hierarchy rule violations (task-93) ─────────────────────────────────────

/// Scan all parent-child ticket pairs on the current branch and report any
/// that violate `allowed_children` constraints in `[[ticket_types]]`.
///
/// If no `[[ticket_types]]` are configured, this check is a no-op. Tickets
/// whose type is not in the configuration are exempt (open-world assumption).
fn check_hierarchy_rules(
    issues: &mut Vec<HealthIssue>,
    db: &Database,
    repo_root: &Path,
    branch: &str,
) {
    let config = match crate::config::Config::load(repo_root) {
        Ok(c) => c,
        Err(_) => return,
    };
    if config.ticket_types.is_empty() {
        return;
    }

    // Fetch all tickets on this branch.
    let tickets = match db.query_tickets(&crate::TicketFilter {
        branch: Some(branch.to_string()),
        ..Default::default()
    }) {
        Ok(t) => t,
        Err(_) => return,
    };

    // Build a lookup: ticket UUID → ticket (for resolving parent types).
    let by_id: std::collections::HashMap<&str, &crate::Ticket> =
        tickets.iter().map(|t| (t.id.as_str(), t)).collect();

    for child in &tickets {
        let parent_id = match child.parent_id.as_deref() {
            Some(pid) => pid,
            None => continue,
        };

        let parent = match by_id.get(parent_id) {
            Some(p) => p,
            None => continue, // parent not on this branch — skip
        };

        // Both sides must have a configured type for the check to apply.
        let parent_type_name = match parent.ticket_type.as_deref() {
            Some(pt) => pt,
            None => continue, // parent untyped → exempt
        };
        let child_type_name = match child.ticket_type.as_deref() {
            Some(ct) => ct,
            None => continue, // child untyped → exempt
        };

        // Look up parent type config.
        let parent_cfg = match config
            .ticket_types
            .iter()
            .find(|t| t.name == parent_type_name)
        {
            Some(cfg) => cfg,
            None => continue, // parent type not configured → exempt
        };

        // If parent has no allowed_children restriction, anything goes.
        if parent_cfg.allowed_children.is_empty() {
            continue;
        }

        // Violation if child type not in allowed_children.
        if !parent_cfg
            .allowed_children
            .iter()
            .any(|ac| ac == child_type_name)
        {
            let detail = format!(
                "Ticket {child_slug} (type '{child_type}') has parent {parent_slug} (type \
                 '{parent_type}'), but {parent_type} does not allow {child_type} children.\n\n\
                 Remediation: change the parent_id or ticket_type in '{child_slug}' to satisfy \
                 the hierarchy constraint, or update [[ticket_types]] in .ticketry.toml.",
                child_slug = child.slug,
                child_type = child_type_name,
                parent_slug = parent.slug,
                parent_type = parent_type_name,
            );
            issues.push(HealthIssue {
                severity: Severity::Error,
                code: "HIERARCHY_VIOLATION",
                title: format!(
                    "{}: {} does not allow {} children (parent: {})",
                    child.slug, parent_type_name, child_type_name, parent.slug
                ),
                detail,
                fixable: false,
            });
        }
    }
}

// ── Body heading rule violations (task-99) ───────────────────────────────────

/// Scan all ticket bodies on the current branch and report any that violate
/// `body_rules` configured in `[[ticket_types]]`.
///
/// If no ticket type has a non-empty `body_rules` list, this check is a no-op
/// (zero body parsing, zero allocation). Each violation yields one
/// [`HealthIssue`] with `fixable = false` (adding content requires human
/// judgment). Severity is mapped from the rule: `Error` → `Severity::Error`,
/// `Warn` → `Severity::Warning`.
fn check_body_rules(issues: &mut Vec<HealthIssue>, db: &Database, repo_root: &Path, branch: &str) {
    let config = match crate::config::Config::load(repo_root) {
        Ok(c) => c,
        Err(_) => return,
    };

    // Fast-path: no types with body_rules → nothing to do.
    let has_body_rules = config.ticket_types.iter().any(|t| !t.body_rules.is_empty());
    if !has_body_rules {
        return;
    }

    let tickets = match db.query_tickets(&crate::TicketFilter {
        branch: Some(branch.to_string()),
        ..Default::default()
    }) {
        Ok(t) => t,
        Err(_) => return,
    };

    for ticket in &tickets {
        let type_name = match ticket.ticket_type.as_deref() {
            Some(t) => t,
            None => continue,
        };
        let type_cfg = match config.ticket_types.iter().find(|t| t.name == type_name) {
            Some(c) => c,
            None => continue,
        };
        if type_cfg.body_rules.is_empty() {
            continue;
        }

        let violations = body_rule_violations(&ticket.description, &type_cfg.body_rules);
        for v in violations {
            let (severity, severity_label) = match v.rule.severity {
                ConfigSeverity::Error => (Severity::Error, "error"),
                ConfigSeverity::Warn => (Severity::Warning, "warning"),
            };
            let detail = format!(
                "Ticket {slug} (type '{ticket_type}') is missing a required heading.\n\n\
                 Expected: a level-{level} heading with text '{heading}' (case-insensitive).\n\
                 Severity: {severity_label}\n\n\
                 Remediation: add a '{heading}' heading at level {level} to the ticket body.",
                slug = ticket.slug,
                ticket_type = type_name,
                level = v.rule.level,
                heading = v.rule.heading,
                severity_label = severity_label,
            );
            issues.push(HealthIssue {
                severity,
                code: "BODY_RULE_VIOLATION",
                title: format!(
                    "{}: missing required heading '{}' (level {})",
                    ticket.slug, v.rule.heading, v.rule.level
                ),
                detail,
                fixable: false,
            });
        }
    }
}

/// Detect ticket files still using the legacy milestone format.
fn check_milestone_migration(issues: &mut Vec<HealthIssue>, repo_root: &Path) {
    let legacy = match crate::milestone_migration::find_legacy_files(repo_root) {
        Ok(f) => f,
        Err(_) => return,
    };
    if legacy.is_empty() {
        return;
    }

    let mut detail = String::from(
        "Some ticket files use the legacy milestone format. \
         Run `ticketry fix` to migrate them to `ticket_type: milestone` and \
         `relations.contains`.\n",
    );
    for item in &legacy {
        let rel = item
            .path
            .strip_prefix(repo_root)
            .unwrap_or(&item.path)
            .display();
        detail.push_str(&format!("\n  {rel}: {}", item.reasons.join(", ")));
    }

    issues.push(HealthIssue::warn(
        "MILESTONE_MIGRATION",
        format!(
            "{} ticket file(s) use legacy milestone format",
            legacy.len()
        ),
        detail,
        true,
    ));
}

// ── Fixes ────────────────────────────────────────────────────────────────────

/// Run auto-fixes for all fixable issues found by health checks.
/// Returns a summary of what was fixed.
pub fn run_fixes(db: &Database, repo_root: &Path, branch: &str) -> Result<Vec<String>> {
    let issues = run_checks(db, repo_root, branch);
    let mut fixed = Vec::new();

    for issue in &issues {
        if !issue.fixable {
            continue;
        }
        match issue.code {
            "DB_TRACKED_IN_GIT" => {
                if fix_db_not_tracked(repo_root).is_ok() {
                    fixed.push("Untracked .ticketry/index.db from git".to_string());
                }
            }
            "NO_GITIGNORE" | "GITIGNORE_MISSING_ENTRY" => {
                if fix_gitignore(repo_root).is_ok() {
                    fixed.push("Added /.ticketry/index.db to .gitignore".to_string());
                }
            }
            "DEPENDS_ON_SLUGS" => {
                if let Ok(count) = fix_depends_on_slugs(db, repo_root, branch) {
                    fixed.push(format!(
                        "Normalized {} depends_on reference(s) from slugs to UUIDs",
                        count
                    ));
                }
            }
            "BARE_TICKET_REFS" | "STALE_TICKET_LINKS" => {
                if let Ok((files, bare, stale)) = fix_ticket_refs(db, repo_root, branch) {
                    let mut parts: Vec<String> = Vec::new();
                    if bare > 0 {
                        parts.push(format!("{bare} bare reference(s) converted to links"));
                    }
                    if stale > 0 {
                        parts.push(format!("{stale} stale link(s) updated"));
                    }
                    if !parts.is_empty() {
                        fixed.push(format!(
                            "Fixed ticket references in {} file(s): {}",
                            files,
                            parts.join(", ")
                        ));
                    }
                }
            }
            "MILESTONE_MIGRATION" => {
                if let Ok(count) = crate::milestone_migration::migrate_all(db, repo_root, branch) {
                    if count > 0 {
                        fixed.push(format!(
                            "Migrated {count} ticket file(s) to milestone type + relations format"
                        ));
                    }
                }
            }
            _ => {}
        }
    }

    Ok(fixed)
}

fn fix_db_not_tracked(repo_root: &Path) -> Result<()> {
    let output = std::process::Command::new("git")
        .args(["rm", "--cached", "-r", "-q", ".ticketry/"])
        .current_dir(repo_root)
        .output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(crate::Error::Git(git2::Error::from_str(&format!(
            "git rm --cached failed: {stderr}"
        ))));
    }
    Ok(())
}

fn fix_gitignore(repo_root: &Path) -> Result<()> {
    use std::io::Write;
    let gi_path = repo_root.join(".gitignore");
    let new_entry = "/.ticketry/index.db";

    if gi_path.exists() {
        let existing = std::fs::read_to_string(&gi_path)?;

        // Check if old broad entry exists and replace it
        let lines: Vec<&str> = existing.lines().collect();
        let has_old_entry = lines.iter().any(|l| {
            let trimmed = l.trim();
            trimmed == "/.ticketry/" || trimmed == ".ticketry/"
        });

        if has_old_entry {
            // Remove old entries and write new entry
            let filtered_lines: Vec<&str> = lines
                .into_iter()
                .filter(|l| {
                    let trimmed = l.trim();
                    trimmed != "/.ticketry/" && trimmed != ".ticketry/"
                })
                .collect();

            let mut content = filtered_lines.join("\n");
            if !content.is_empty() && !content.ends_with('\n') {
                content.push('\n');
            }
            if !content.is_empty() {
                content.push_str(new_entry);
                content.push('\n');
            } else {
                content = format!("{}\n", new_entry);
            }
            std::fs::write(&gi_path, content)?;
        } else {
            // Append new entry if not already present
            let has_new_entry = lines.iter().any(|l| l.trim() == new_entry);
            if !has_new_entry {
                let mut f = std::fs::OpenOptions::new().append(true).open(&gi_path)?;
                if !existing.ends_with('\n') {
                    f.write_all(b"\n")?;
                }
                f.write_all(format!("{}\n", new_entry).as_bytes())?;
            }
        }
    } else {
        std::fs::write(&gi_path, format!("{}\n", new_entry))?;
    }
    Ok(())
}

/// Normalize depends_on entries from slugs to UUIDs across all ticket files
/// on a branch. First upgrades any tickets with slug-based IDs to UUID format
/// (handling tickets created manually without ticketry CLI/MCP), then resolves
/// slug-based `depends_on` references to UUIDs. Returns the number of files modified.
fn fix_depends_on_slugs(db: &Database, repo_root: &Path, branch: &str) -> Result<usize> {
    let paths = crate::parser::scan_repo(repo_root)?;
    let mut count = 0;

    // Pass 1: upgrade tickets with slug-based IDs to UUID format.
    for path in &paths {
        if crate::db::upgrade_slug_id_to_uuid(path)? {
            // Re-parse and re-upsert so the DB has the new UUID ID
            // (needed for resolve_dependency_ids in Pass 2).
            if let Ok(ticket) = crate::parser::parse_ticket_file(path, branch) {
                db.upsert_ticket(&ticket)?;
            }
            count += 1;
        }
    }

    // Pass 2: normalize depends_on slugs → UUIDs now that all tickets
    // have proper UUID IDs.
    for path in &paths {
        if db.normalize_depends_on_in_frontmatter(branch, path)? {
            if let Ok(ticket) = crate::parser::parse_ticket_file(path, branch) {
                db.upsert_ticket(&ticket)?;
            }
            count += 1;
        }
    }

    Ok(count)
}

/// Normalize ticket references in all markdown files: convert bare slug/UUID
/// references to markdown links and update stale links to moved tickets.
/// Returns (files_modified, bare_refs_fixed, stale_links_fixed).
fn fix_ticket_refs(db: &Database, repo_root: &Path, branch: &str) -> Result<(usize, usize, usize)> {
    let index = crate::reference::TicketIndex::from_db(db, repo_root, branch)?;
    crate::reference::normalize_all_files(repo_root, &index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ticket::Ticket;
    use chrono::Utc;
    use std::collections::HashMap;
    use tempfile::TempDir;

    /// Minimal `.ticketry.toml` with one workflow rule that fires when a ticket
    /// transitions to "done" but lacks a required `reviewed` field.
    fn write_config_with_rule(dir: &TempDir) {
        let toml = r#"
[statuses]
list = ["todo", "in-progress", "done"]
default = "todo"

[[workflow.rules]]
code = "review-required"
on_transition_to = "done"
message = "Ticket must be reviewed before marking done."
require = { field = "reviewed", present = true }
"#;
        std::fs::write(dir.path().join(".ticketry.toml"), toml).unwrap();
    }

    /// Build a minimal Ticket suitable for `upsert_ticket` — only the fields
    /// that matter for this test need meaningful values.
    fn make_ticket(
        id: &str,
        slug: &str,
        status: &str,
        extra: HashMap<String, serde_yaml::Value>,
    ) -> Ticket {
        Ticket {
            id: id.to_string(),
            slug: slug.to_string(),
            status: status.to_string(),
            branch: "main".to_string(),
            title: "Test ticket".to_string(),
            assignee: None,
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
            ticket_type: None,
            is_milestone: false,
            parent_id: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            path: std::path::PathBuf::from("/tmp/test.task.md"),
            description: String::new(),
            extra,
        }
    }

    #[test]
    fn check_workflow_rules_surfaces_violation_for_missing_required_field() {
        let dir = TempDir::new().unwrap();
        write_config_with_rule(&dir);

        // Create a DB in the temp dir.
        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        // Ticket is "done" but missing the `reviewed` field → should violate.
        let ticket = make_ticket(
            "aaaaaaaa-0000-0000-0000-000000000001",
            "task-1",
            "done",
            HashMap::new(), // no `reviewed` field
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_workflow_rules(&mut issues, &db, dir.path(), "main");

        assert_eq!(issues.len(), 1, "expected exactly one violation");
        let issue = &issues[0];
        assert_eq!(issue.code, "WORKFLOW_RULE_VIOLATION");
        assert!(!issue.fixable, "workflow violations are never auto-fixable");
        assert!(issue.detail.contains("task-1"), "detail must name the slug");
        assert!(
            issue.detail.contains("review-required"),
            "detail must name the rule code"
        );
        assert!(issue.detail.contains("done"), "detail must name the status");
    }

    #[test]
    fn check_workflow_rules_no_issue_when_requirement_satisfied() {
        let dir = TempDir::new().unwrap();
        write_config_with_rule(&dir);

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        // Ticket is "done" AND has `reviewed: true` → no violation.
        let mut extra = HashMap::new();
        extra.insert("reviewed".to_string(), serde_yaml::Value::Bool(true));
        let ticket = make_ticket(
            "aaaaaaaa-0000-0000-0000-000000000002",
            "task-2",
            "done",
            extra,
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_workflow_rules(&mut issues, &db, dir.path(), "main");

        assert!(issues.is_empty(), "satisfied rule must produce no issue");
    }

    #[test]
    fn check_workflow_rules_ignores_tickets_in_other_statuses() {
        let dir = TempDir::new().unwrap();
        write_config_with_rule(&dir);

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        // Ticket is "todo" (not "done") — the rule does not fire.
        let ticket = make_ticket(
            "aaaaaaaa-0000-0000-0000-000000000003",
            "task-3",
            "todo",
            HashMap::new(),
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_workflow_rules(&mut issues, &db, dir.path(), "main");

        assert!(
            issues.is_empty(),
            "rule for 'done' must not fire on a 'todo' ticket"
        );
    }

    #[test]
    fn check_workflow_rules_one_issue_per_violation_no_duplicates() {
        let dir = TempDir::new().unwrap();
        // Two rules, both firing on the same ticket.
        let toml = r#"
[statuses]
list = ["todo", "done"]
default = "todo"

[[workflow.rules]]
code = "rule-a"
on_transition_to = "done"
message = "Field a required."
require = { field = "a", present = true }

[[workflow.rules]]
code = "rule-b"
on_transition_to = "done"
message = "Field b required."
require = { field = "b", present = true }
"#;
        std::fs::write(dir.path().join(".ticketry.toml"), toml).unwrap();

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        let ticket = make_ticket(
            "aaaaaaaa-0000-0000-0000-000000000004",
            "task-4",
            "done",
            HashMap::new(), // both a and b missing
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_workflow_rules(&mut issues, &db, dir.path(), "main");

        // Expect two issues — one per rule violation.
        assert_eq!(
            issues.len(),
            2,
            "each rule violation must produce its own health issue"
        );
        let codes: Vec<&str> = issues.iter().map(|i| i.detail.as_str()).collect();
        assert!(codes.iter().any(|d| d.contains("rule-a")));
        assert!(codes.iter().any(|d| d.contains("rule-b")));
    }

    // ── check_field_schema tests (task-92) ────────────────────────────────────

    /// Write a `.ticketry.toml` with one `[[ticket_types]]` entry that has a
    /// required `severity` enum field.
    fn write_config_with_field_schema(dir: &TempDir) {
        let toml = r#"
[statuses]
list = ["todo", "done"]
default = "todo"

[[ticket_types]]
name = "bug"
prefix = "bug"

  [[ticket_types.fields]]
  name = "severity"
  type = "enum"
  required = true
  allowed_values = ["low", "medium", "high"]
"#;
        std::fs::write(dir.path().join(".ticketry.toml"), toml).unwrap();
    }

    fn make_typed_ticket(
        id: &str,
        slug: &str,
        ticket_type: Option<&str>,
        extra: HashMap<String, serde_yaml::Value>,
    ) -> Ticket {
        Ticket {
            id: id.to_string(),
            slug: slug.to_string(),
            status: "todo".to_string(),
            branch: "main".to_string(),
            title: "Test ticket".to_string(),
            assignee: None,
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
            ticket_type: ticket_type.map(|s| s.to_string()),
            is_milestone: false,
            parent_id: None,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            path: std::path::PathBuf::from("/tmp/test.task.md"),
            description: String::new(),
            extra,
        }
    }

    #[test]
    fn check_field_schema_surfaces_missing_required_field() {
        let dir = TempDir::new().unwrap();
        write_config_with_field_schema(&dir);

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        // Bug ticket missing the required `severity` field.
        let ticket = make_typed_ticket(
            "aaaaaaaa-0000-0000-0000-000000000010",
            "bug-1",
            Some("bug"),
            HashMap::new(),
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_field_schema(&mut issues, &db, dir.path(), "main");

        assert_eq!(issues.len(), 1, "expected one field schema violation");
        let issue = &issues[0];
        assert_eq!(issue.code, "FIELD_SCHEMA_VIOLATION");
        assert!(!issue.fixable);
        assert!(issue.detail.contains("bug-1"), "detail must name the slug");
        assert!(
            issue.detail.contains("severity"),
            "detail must name the field"
        );
    }

    #[test]
    fn check_field_schema_no_issue_when_required_field_present() {
        let dir = TempDir::new().unwrap();
        write_config_with_field_schema(&dir);

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        let mut extra = HashMap::new();
        extra.insert(
            "severity".to_string(),
            serde_yaml::Value::String("high".to_string()),
        );
        let ticket = make_typed_ticket(
            "aaaaaaaa-0000-0000-0000-000000000011",
            "bug-2",
            Some("bug"),
            extra,
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_field_schema(&mut issues, &db, dir.path(), "main");

        assert!(issues.is_empty(), "valid field value must produce no issue");
    }

    #[test]
    fn check_field_schema_skips_unconfigured_type() {
        let dir = TempDir::new().unwrap();
        write_config_with_field_schema(&dir);

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        // Type "task" is not in the config — skip validation entirely.
        let ticket = make_typed_ticket(
            "aaaaaaaa-0000-0000-0000-000000000012",
            "task-1",
            Some("task"),
            HashMap::new(),
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_field_schema(&mut issues, &db, dir.path(), "main");

        assert!(issues.is_empty(), "unconfigured type must be skipped");
    }

    #[test]
    fn check_field_schema_skips_ticket_with_no_type() {
        let dir = TempDir::new().unwrap();
        write_config_with_field_schema(&dir);

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();

        // No ticket_type set — must not produce violations.
        let ticket = make_typed_ticket(
            "aaaaaaaa-0000-0000-0000-000000000013",
            "task-2",
            None,
            HashMap::new(),
        );
        db.upsert_ticket(&ticket).unwrap();

        let mut issues = Vec::new();
        check_field_schema(&mut issues, &db, dir.path(), "main");

        assert!(issues.is_empty(), "ticket with no type must be skipped");
    }

    #[test]
    fn ticket_fields_from_db_includes_core_and_extra_fields() {
        let mut extra = HashMap::new();
        extra.insert("reviewed".to_string(), serde_yaml::Value::Bool(true));
        extra.insert(
            "pr_url".to_string(),
            serde_yaml::Value::String("https://example.com/1".to_string()),
        );

        let ticket = make_ticket(
            "aaaaaaaa-0000-0000-0000-000000000005",
            "task-5",
            "done",
            extra,
        );
        let fields = ticket_fields_from_db(&ticket);

        assert_eq!(
            fields.get("status"),
            Some(&serde_json::Value::String("done".to_string()))
        );
        assert_eq!(fields.get("reviewed"), Some(&serde_json::Value::Bool(true)));
        assert_eq!(
            fields.get("pr_url"),
            Some(&serde_json::Value::String(
                "https://example.com/1".to_string()
            ))
        );
    }

    // ── check_body_rules tests (task-99) ───────────────────────────────────────

    fn write_config_with_body_rules(dir: &TempDir, severity: &str) {
        let toml = format!(
            r#"
[statuses]
list = ["todo", "done"]
default = "todo"

[[ticket_types]]
name = "task"
prefix = "task"

  [[ticket_types.body_rules]]
  type = "required_heading"
  heading = "Goals"
  level = 2
  severity = "{severity}"
"#
        );
        std::fs::write(dir.path().join(".ticketry.toml"), toml).unwrap();
    }

    fn make_body_rule_ticket(id: &str, slug: &str, body: &str) -> Ticket {
        let mut ticket = make_typed_ticket(id, slug, Some("task"), HashMap::new());
        ticket.description = body.to_string();
        ticket
    }

    #[test]
    fn check_body_rules_surfaces_error_violation() {
        let dir = TempDir::new().unwrap();
        write_config_with_body_rules(&dir, "error");

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();
        db.upsert_ticket(&make_body_rule_ticket(
            "aaaaaaaa-0000-0000-0000-000000000020",
            "task-20",
            "## Background\n\nNo goals section.",
        ))
        .unwrap();

        let mut issues = Vec::new();
        check_body_rules(&mut issues, &db, dir.path(), "main");

        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "BODY_RULE_VIOLATION");
        assert_eq!(issues[0].severity, Severity::Error);
        assert!(!issues[0].fixable);
        assert!(issues[0].detail.contains("task-20"));
        assert!(issues[0].detail.contains("Goals"));
    }

    #[test]
    fn check_body_rules_maps_warning_severity_alias() {
        let dir = TempDir::new().unwrap();
        write_config_with_body_rules(&dir, "warning");

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();
        db.upsert_ticket(&make_body_rule_ticket(
            "aaaaaaaa-0000-0000-0000-000000000021",
            "task-21",
            "## Background\n\nNo goals section.",
        ))
        .unwrap();

        let mut issues = Vec::new();
        check_body_rules(&mut issues, &db, dir.path(), "main");

        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].severity, Severity::Warning);
    }

    #[test]
    fn check_body_rules_ignores_headings_inside_fenced_code() {
        let dir = TempDir::new().unwrap();
        write_config_with_body_rules(&dir, "error");

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();
        db.upsert_ticket(&make_body_rule_ticket(
            "aaaaaaaa-0000-0000-0000-000000000022",
            "task-22",
            "```\n## Goals\n```\n\nNo real goals section.",
        ))
        .unwrap();

        let mut issues = Vec::new();
        check_body_rules(&mut issues, &db, dir.path(), "main");

        assert_eq!(
            issues.len(),
            1,
            "heading inside fenced code must not satisfy the rule"
        );
    }

    #[test]
    fn check_milestone_migration_surfaces_legacy_files() {
        let dir = TempDir::new().unwrap();
        let work = dir.path().join("work");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(
            work.join("milestone-1.milestone.md"),
            "---\n\
id: ms-1\n\
slug: milestone-1\n\
status: todo\n\
is_milestone: true\n\
title: M\n\
created_at: '2024-01-01T00:00:00Z'\n\
updated_at: '2024-01-01T00:00:00Z'\n\
---\n",
        )
        .unwrap();

        let mut issues = Vec::new();
        check_milestone_migration(&mut issues, dir.path());
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "MILESTONE_MIGRATION");
        assert!(issues[0].fixable);
    }

    #[test]
    fn check_body_rules_no_issue_when_heading_present() {
        let dir = TempDir::new().unwrap();
        write_config_with_body_rules(&dir, "error");

        let db_path = dir.path().join(".ticketry").join("index.db");
        let db = Database::open(&db_path).unwrap();
        db.upsert_ticket(&make_body_rule_ticket(
            "aaaaaaaa-0000-0000-0000-000000000023",
            "task-23",
            "## goals\n\nCase-insensitive match.",
        ))
        .unwrap();

        let mut issues = Vec::new();
        check_body_rules(&mut issues, &db, dir.path(), "main");

        assert!(issues.is_empty());
    }
}
