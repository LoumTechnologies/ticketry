use std::collections::{HashMap, HashSet};

use chrono::DateTime;
use rusqlite::{params, types::Value};

use crate::error::Result;
use crate::ticket::{Priority, Ticket};

use super::{looks_like_uuid, Database, FieldFilter, SortSpec, TicketFilter};

/// Parse an RFC-3339 timestamp read from the index. A value that fails to parse
/// falls back to the Unix epoch — never `Utc::now()`, which would make corrupt
/// rows masquerade as freshly updated and sort to the top of `-S updated_at` —
/// and emits a warning so the corruption is surfaced rather than hidden.
fn parse_indexed_timestamp(raw: &str, field: &str, slug: &str) -> DateTime<chrono::Utc> {
    match DateTime::parse_from_rfc3339(raw) {
        Ok(d) => d.with_timezone(&chrono::Utc),
        Err(e) => {
            tracing::warn!(
                "ticket {slug}: unparseable {field} timestamp {raw:?} ({e}); falling back to Unix epoch"
            );
            DateTime::from_timestamp(0, 0).expect("Unix epoch is a valid timestamp")
        }
    }
}

impl Database {
    pub fn query_tickets(&self, filter: &TicketFilter) -> Result<Vec<Ticket>> {
        let mut wheres: Vec<String> = vec![];
        let mut params: Vec<Value> = vec![];

        if let Some(ref b) = filter.branch {
            wheres.push(format!("t.branch = ?{}", params.len() + 1));
            params.push(Value::Text(b.clone()));
        }
        if let Some(ref s) = filter.status {
            wheres.push(format!("t.status = ?{}", params.len() + 1));
            params.push(Value::Text(s.clone()));
        }
        if let Some(ref a) = filter.assignee {
            wheres.push(format!("t.assignee = ?{}", params.len() + 1));
            params.push(Value::Text(a.clone()));
        }
        if let Some(ref p) = filter.parent_id {
            wheres.push(format!("t.parent_id = ?{}", params.len() + 1));
            params.push(Value::Text(p.clone()));
        }
        if let Some(is_ms) = filter.is_milestone {
            if is_ms {
                wheres.push("(t.is_milestone = 1 OR t.ticket_type = 'milestone')".to_string());
            } else {
                wheres.push(
                "(t.is_milestone = 0 AND (t.ticket_type IS NULL OR t.ticket_type != 'milestone'))"
                    .to_string(),
            );
            }
        }
        if let Some(ref ms) = filter.milestone_id {
            let pos = params.len() + 1;
            wheres.push(format!(
            "(EXISTS (SELECT 1 FROM ticket_milestones tm WHERE tm.ticket_id=t.id AND tm.branch=t.branch AND tm.milestone_id=?{pos}) \
             OR EXISTS (SELECT 1 FROM ticket_relations tr WHERE tr.target_id=t.id AND tr.branch=t.branch AND tr.relation_name='contains' AND tr.source_id=?{pos}))"
        ));
            params.push(Value::Text(ms.clone()));
        }
        if let Some(ref lbl) = filter.label {
            wheres.push(format!(
            "EXISTS (SELECT 1 FROM ticket_labels tl WHERE tl.ticket_id=t.id AND tl.branch=t.branch AND tl.label=?{})",
            params.len() + 1
        ));
            params.push(Value::Text(lbl.clone()));
        }
        if let Some(ref tt) = filter.ticket_type {
            wheres.push(format!("t.ticket_type = ?{}", params.len() + 1));
            params.push(Value::Text(tt.clone()));
        }
        if let Some(ref q) = filter.search_query {
            let pattern = format!("%{}%", q.to_lowercase());
            let pos_title = params.len() + 1;
            params.push(Value::Text(pattern.clone()));
            let pos_desc = params.len() + 1;
            params.push(Value::Text(pattern));
            wheres.push(format!(
                "(LOWER(t.title) LIKE ?{pos_title} OR LOWER(t.description) LIKE ?{pos_desc})"
            ));
        }

        // Field filters (core columns or extra JSON).
        for ff in &filter.field_filters {
            let (sql_frag, val) = ff.to_sql(params.len() + 1);
            wheres.push(sql_frag);
            params.push(val);
        }

        let where_clause = if wheres.is_empty() {
            "1=1".to_string()
        } else {
            wheres.join(" AND ")
        };

        // Build ORDER BY clause.
        let order_by = if let Some(ref sort) = filter.sort_by {
            sort.to_order_sql()
        } else {
            "t.id".to_string()
        };

        // Labels/milestones/deps are pulled via correlated subqueries (rather
        // than LEFT JOIN + GROUP_CONCAT(DISTINCT ...)) because SQLite's
        // DISTINCT aggregates only accept a single argument, so
        // GROUP_CONCAT(DISTINCT x, char(31)) is rejected. Deduping in an
        // inner SELECT DISTINCT and folding with a plain (non-DISTINCT)
        // GROUP_CONCAT(x, char(31)) sidesteps that restriction while still
        // using the unit separator so values containing a literal comma
        // (e.g. a label) don't get split apart.
        let sql = format!(
            "SELECT t.id, t.slug, t.branch, t.status, t.parent_id, t.is_milestone,
                t.title, t.description, t.assignee, t.priority,
                t.created_at, t.updated_at, t.path,
                t.plan, t.final_summary, t.extra_json, t.ticket_type,
                (SELECT GROUP_CONCAT(label, char(31)) FROM (SELECT DISTINCT label FROM ticket_labels WHERE ticket_id=t.id AND branch=t.branch)) AS labels,
                (SELECT GROUP_CONCAT(milestone_id, char(31)) FROM (SELECT DISTINCT milestone_id FROM ticket_milestones WHERE ticket_id=t.id AND branch=t.branch)) AS milestone_ids,
                (SELECT GROUP_CONCAT(depends_on_id, char(31)) FROM (SELECT DISTINCT depends_on_id FROM ticket_dependencies WHERE ticket_id=t.id AND branch=t.branch)) AS dep_ids
         FROM tickets t
         WHERE {where_clause}
         ORDER BY {order_by}"
        );

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |row| {
            let priority_str: Option<String> = row.get(9)?;
            let priority = priority_str.and_then(|s| s.parse::<Priority>().ok());

            let slug_str: String = row.get(1)?;
            let created_str: String = row.get(10)?;
            let updated_str: String = row.get(11)?;
            let path_str: String = row.get(12)?;

            let plan: Option<String> = row.get(13)?;
            let final_summary: Option<String> = row.get(14)?;

            let extra_json_str: Option<String> = row.get(15)?;
            let ticket_type: Option<String> = row.get(16)?;
            let labels_str: Option<String> = row.get(17)?;
            let ms_str: Option<String> = row.get(18)?;
            let dep_str: Option<String> = row.get(19)?;

            let created_at = parse_indexed_timestamp(&created_str, "created_at", &slug_str);
            let updated_at = parse_indexed_timestamp(&updated_str, "updated_at", &slug_str);

            Ok(Ticket {
                id: row.get(0)?,
                slug: row.get(1)?,
                branch: row.get(2)?,
                status: row.get(3)?,
                parent_id: row.get(4)?,
                is_milestone: row.get::<_, i32>(5)? != 0,
                title: row.get(6)?,
                description: row.get(7)?,
                assignee: row.get(8)?,
                priority,
                plan,
                final_summary,
                ticket_type,
                created_at,
                updated_at,
                path: std::path::PathBuf::from(path_str),
                labels: labels_str
                    .map(|s| s.split('\u{1f}').map(str::to_string).collect())
                    .unwrap_or_default(),
                milestones: ms_str
                    .map(|s| s.split('\u{1f}').map(str::to_string).collect())
                    .unwrap_or_default(),
                // Populated below by load_relations_into.
                relations: std::collections::BTreeMap::new(),
                depends_on: dep_str
                    .map(|s| s.split('\u{1f}').map(str::to_string).collect())
                    .unwrap_or_default(),
                // Populated on demand by enrich_ticket
                acceptance_criteria: vec![],
                notes: vec![],
                references: vec![],
                extra: extra_json_str
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default(),
            })
        })?;

        let mut tickets = vec![];
        for row in rows {
            tickets.push(row?);
        }
        self.load_relations_into(&mut tickets)?;
        Ok(tickets)
    }

    /// Recursively collect all descendant IDs (children, grandchildren, etc.)
    /// for a given ticket. Breadth-first traversal with cycle protection.
    pub fn get_descendant_ids(
        &self,
        parent_id: &str,
        branch: &str,
    ) -> Result<std::collections::HashSet<String>> {
        let mut all = std::collections::HashSet::new();
        let mut queue: Vec<String> = vec![parent_id.to_string()];
        while let Some(current) = queue.pop() {
            let children = self.query_tickets(&TicketFilter {
                branch: Some(branch.to_string()),
                parent_id: Some(current),
                ..Default::default()
            })?;
            for child in children {
                if all.insert(child.id.clone()) {
                    queue.push(child.id.clone());
                }
            }
        }
        Ok(all)
    }

    /// Return all slugs matching a LIKE pattern on a given branch.
    pub fn get_slugs_matching(&self, branch: &str, pattern: &str) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT slug FROM tickets WHERE branch=?1 AND slug LIKE ?2")?;
        let rows = stmt.query_map(params![branch, pattern], |row| row.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Look up tickets by slug on a given branch. Returns all matches (may be >1 if
    /// slugs collide — e.g. after importing from another branch).
    pub fn get_tickets_by_slug(&self, slug: &str, branch: &str) -> Result<Vec<Ticket>> {
        let filter = TicketFilter {
            branch: Some(branch.to_string()),
            ..Default::default()
        };
        let mut tickets = self.query_tickets(&filter)?;
        tickets.retain(|t| t.slug == slug);
        Ok(tickets)
    }

    /// Returns (branch, status) pairs for a ticket ID across all indexed branches.
    pub fn get_ticket_branch_states(&self, id: &str) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT branch, status FROM tickets WHERE id=?1 ORDER BY branch")?;
        let rows = stmt.query_map(params![id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// IDs of tickets that appear on three or more branches with differing statuses.
    ///
    /// Requiring ≥3 branches avoids false positives from stale branches: if a ticket
    /// only exists on two branches with different statuses, the most likely cause is
    /// that one branch is simply out of date — not that someone independently modified
    /// the ticket's status.
    pub fn find_divergent_ticket_ids(&self) -> Result<HashSet<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM tickets GROUP BY id HAVING COUNT(DISTINCT status) > 1 AND COUNT(*) > 2",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<HashSet<_>>>()?)
    }

    /// Returns one representative snapshot per ticket ID that exists on at least
    /// one branch other than `current_branch` but is absent from `current_branch`.
    pub fn get_tickets_not_on_branch(&self, current_branch: &str) -> Result<Vec<Ticket>> {
        let all = self.query_tickets(&TicketFilter::default())?;
        let current_ids: HashSet<String> = all
            .iter()
            .filter(|t| t.branch == current_branch)
            .map(|t| t.id.clone())
            .collect();
        let mut by_id: HashMap<String, Ticket> = HashMap::new();
        for t in all {
            if t.branch == current_branch || current_ids.contains(&t.id) {
                continue;
            }
            let entry = by_id.entry(t.id.clone()).or_insert_with(|| t.clone());
            if t.updated_at > entry.updated_at {
                *entry = t;
            }
        }
        let mut result: Vec<Ticket> = by_id.into_values().collect();
        result.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(result)
    }

    /// Return tickets that have no unfinished dependencies and are not milestones.
    /// Non-terminal tickets (per config) with all depends_on tickets in terminal status,
    /// or no dependencies at all.
    pub fn query_unblocked(
        &self,
        milestone_id: Option<&str>,
        field_filters: &[FieldFilter],
        sort_by: Option<&SortSpec>,
        config: &crate::Config,
    ) -> Result<Vec<Ticket>> {
        let terminals = config.terminal_statuses();
        let term_list = if terminals.is_empty() {
            "''".to_string()
        } else {
            format!("'{}'", terminals.join("','"))
        };

        // See query_tickets for why labels/milestones/deps are pulled via
        // correlated subqueries rather than LEFT JOIN + GROUP_CONCAT(DISTINCT
        // ...): SQLite's DISTINCT aggregates only accept a single argument.
        let mut sql = format!(
        "SELECT t.id, t.slug, t.branch, t.status, t.parent_id, t.is_milestone,
                t.title, t.description, t.assignee, t.priority,
                t.created_at, t.updated_at, t.path,
                t.plan, t.final_summary, t.extra_json, t.ticket_type,
                (SELECT GROUP_CONCAT(label, char(31)) FROM (SELECT DISTINCT label FROM ticket_labels WHERE ticket_id=t.id AND branch=t.branch)) AS labels,
                (SELECT GROUP_CONCAT(milestone_id, char(31)) FROM (SELECT DISTINCT milestone_id FROM ticket_milestones WHERE ticket_id=t.id AND branch=t.branch)) AS milestone_ids,
                (SELECT GROUP_CONCAT(depends_on_id, char(31)) FROM (SELECT DISTINCT depends_on_id FROM ticket_dependencies WHERE ticket_id=t.id AND branch=t.branch)) AS dep_ids
         FROM tickets t
         WHERE t.is_milestone = 0
           AND t.status NOT IN ({term_list})
           AND NOT EXISTS (
             SELECT 1 FROM ticket_dependencies td
             JOIN tickets dep ON (dep.id = td.depends_on_id OR dep.slug = td.depends_on_id) AND dep.branch = t.branch
             WHERE td.ticket_id = t.id AND td.branch = t.branch
               AND dep.status NOT IN ({term_list})
           )",
    );

        let mut params_vec: Vec<Value> = vec![];

        if let Some(ms_id) = milestone_id {
            sql.push_str(&format!(
            " AND EXISTS (SELECT 1 FROM ticket_milestones tm2 WHERE tm2.ticket_id=t.id AND tm2.branch=t.branch AND tm2.milestone_id=?{})",
            params_vec.len() + 1
        ));
            params_vec.push(Value::Text(ms_id.to_string()));
        }

        // Field filters.
        for ff in field_filters {
            let (sql_frag, val) = ff.to_sql(params_vec.len() + 1);
            sql.push_str(&format!(" AND {}", sql_frag));
            params_vec.push(val);
        }

        // Order by.
        let order = if let Some(sort) = sort_by {
            sort.to_order_sql()
        } else {
            "t.slug".to_string()
        };
        sql.push_str(&format!(" ORDER BY {}", order));

        self.query_tickets_raw(&sql, &params_vec)
    }

    /// Return tickets that are blocked: either in 'blocked' status, or have at
    /// least one dependency that is not terminal (per config). Excludes milestones.
    pub fn query_blocked(
        &self,
        milestone_id: Option<&str>,
        field_filters: &[FieldFilter],
        sort_by: Option<&SortSpec>,
        config: &crate::Config,
    ) -> Result<Vec<Ticket>> {
        let terminals = config.terminal_statuses();
        let term_list = if terminals.is_empty() {
            "''".to_string()
        } else {
            format!("'{}'", terminals.join("','"))
        };

        // See query_tickets for why labels/milestones/deps are pulled via
        // correlated subqueries rather than LEFT JOIN + GROUP_CONCAT(DISTINCT
        // ...): SQLite's DISTINCT aggregates only accept a single argument.
        let mut sql = format!(
        "SELECT t.id, t.slug, t.branch, t.status, t.parent_id, t.is_milestone,
                t.title, t.description, t.assignee, t.priority,
                t.created_at, t.updated_at, t.path,
                t.plan, t.final_summary, t.extra_json, t.ticket_type,
                (SELECT GROUP_CONCAT(label, char(31)) FROM (SELECT DISTINCT label FROM ticket_labels WHERE ticket_id=t.id AND branch=t.branch)) AS labels,
                (SELECT GROUP_CONCAT(milestone_id, char(31)) FROM (SELECT DISTINCT milestone_id FROM ticket_milestones WHERE ticket_id=t.id AND branch=t.branch)) AS milestone_ids,
                (SELECT GROUP_CONCAT(depends_on_id, char(31)) FROM (SELECT DISTINCT depends_on_id FROM ticket_dependencies WHERE ticket_id=t.id AND branch=t.branch)) AS dep_ids
         FROM tickets t
         WHERE t.is_milestone = 0
           AND t.status NOT IN ({term_list})
           AND (
             t.status = 'blocked'
             OR EXISTS (
               SELECT 1 FROM ticket_dependencies td2
               JOIN tickets dep ON (dep.id = td2.depends_on_id OR dep.slug = td2.depends_on_id) AND dep.branch = t.branch
               WHERE td2.ticket_id = t.id AND td2.branch = t.branch
                 AND dep.status NOT IN ({term_list})
               )
           )",
    );

        let mut params_vec: Vec<Value> = vec![];

        if let Some(ms_id) = milestone_id {
            sql.push_str(&format!(
            " AND EXISTS (SELECT 1 FROM ticket_milestones tm2 WHERE tm2.ticket_id=t.id AND tm2.branch=t.branch AND tm2.milestone_id=?{})",
            params_vec.len() + 1
        ));
            params_vec.push(Value::Text(ms_id.to_string()));
        }

        // Field filters.
        for ff in field_filters {
            let (sql_frag, val) = ff.to_sql(params_vec.len() + 1);
            sql.push_str(&format!(" AND {}", sql_frag));
            params_vec.push(val);
        }

        // Order by.
        let order = if let Some(sort) = sort_by {
            sort.to_order_sql()
        } else {
            "t.slug".to_string()
        };
        sql.push_str(&format!(" ORDER BY {}", order));

        self.query_tickets_raw(&sql, &params_vec)
    }

    /// Execute a raw SELECT that returns ticket rows, using the same column layout
    /// as query_tickets. Internal helper for query_unblocked/query_blocked.
    fn query_tickets_raw(&self, sql: &str, params: &[Value]) -> Result<Vec<Ticket>> {
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |row| {
            let priority_str: Option<String> = row.get(9)?;
            let priority = priority_str.and_then(|s| s.parse::<Priority>().ok());
            let slug_str: String = row.get(1)?;
            let created_str: String = row.get(10)?;
            let updated_str: String = row.get(11)?;
            let path_str: String = row.get(12)?;
            let plan: Option<String> = row.get(13)?;
            let final_summary: Option<String> = row.get(14)?;
            let extra_json_str: Option<String> = row.get(15)?;
            let ticket_type: Option<String> = row.get(16)?;
            let labels_str: Option<String> = row.get(17)?;
            let ms_str: Option<String> = row.get(18)?;
            let dep_str: Option<String> = row.get(19)?;
            let created_at = parse_indexed_timestamp(&created_str, "created_at", &slug_str);
            let updated_at = parse_indexed_timestamp(&updated_str, "updated_at", &slug_str);
            Ok(Ticket {
                id: row.get(0)?,
                slug: row.get(1)?,
                branch: row.get(2)?,
                status: row.get(3)?,
                parent_id: row.get(4)?,
                is_milestone: row.get::<_, i32>(5)? != 0,
                title: row.get(6)?,
                description: row.get(7)?,
                assignee: row.get(8)?,
                priority,
                plan,
                final_summary,
                ticket_type,
                created_at,
                updated_at,
                path: std::path::PathBuf::from(path_str),
                labels: labels_str
                    .map(|s| s.split('\u{1f}').map(str::to_string).collect())
                    .unwrap_or_default(),
                milestones: ms_str
                    .map(|s| s.split('\u{1f}').map(str::to_string).collect())
                    .unwrap_or_default(),
                relations: std::collections::BTreeMap::new(),
                depends_on: dep_str
                    .map(|s| s.split('\u{1f}').map(str::to_string).collect())
                    .unwrap_or_default(),
                acceptance_criteria: vec![],
                notes: vec![],
                references: vec![],
                extra: extra_json_str
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default(),
            })
        })?;
        let mut tickets = vec![];
        for row in rows {
            tickets.push(row?);
        }
        self.load_relations_into(&mut tickets)?;
        Ok(tickets)
    }

    /// Resolve a milestone slug (e.g. "milestone-10") to its UUID.
    /// Returns `Some(uuid)` if a milestone with that slug exists on the branch,
    /// `None` otherwise.
    pub fn resolve_milestone_slug(&self, branch: &str, slug: &str) -> Result<Option<String>> {
        let mut stmt = self
        .conn
        .prepare(
            "SELECT id FROM tickets WHERE branch=?1 AND slug=?2 AND (is_milestone=1 OR ticket_type='milestone')",
        )?;
        let mut rows = stmt.query_map(params![branch, slug], |row| row.get::<_, String>(0))?;
        Ok(rows.next().transpose()?)
    }

    /// Returns (ticket_id, milestone_id) pairs where a ticket references a milestone
    /// that is not present in the DB on the same branch. An empty result means the DB
    /// is consistent; a non-empty result means a milestone is missing — either the DB
    /// is stale or the milestone was deleted without updating the tickets that reference it.
    pub fn find_orphaned_milestone_refs(&self, branch: &str) -> Result<Vec<(String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT tm.ticket_id, tm.milestone_id
         FROM ticket_milestones tm
         WHERE tm.branch = ?1
           AND NOT EXISTS (
             SELECT 1 FROM tickets t
             WHERE t.id = tm.milestone_id
               AND t.branch = tm.branch
               AND (t.is_milestone = 1 OR t.ticket_type = 'milestone')
           )",
        )?;
        let rows = stmt.query_map(params![branch], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    // ── Automation helpers (task-85) ──────────────────────────────────────────

    /// Return the IDs of all tickets on `branch` whose `depends_on` list includes
    /// `ticket_id`.  These are the **dependents** (reverse dependency edges): the
    /// tickets that are waiting on `ticket_id` to finish.  Results are sorted for
    /// determinism.
    pub fn get_dependents(&self, ticket_id: &str, branch: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT ticket_id FROM ticket_dependencies
         WHERE depends_on_id = ?1 AND branch = ?2
         ORDER BY ticket_id",
        )?;
        let rows = stmt.query_map(params![ticket_id, branch], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    // ── End automation helpers ────────────────────────────────────────────────

    /// Return (ticket_id, depends_on_id) pairs where the depends_on_id is a slug
    /// (not a UUID) that **can** be normalized — i.e. the target ticket exists
    /// and has a proper UUID id, so the slug can be resolved. References to
    /// tickets that themselves use slug-based ids (legacy/manual format) are
    /// not reported since there is no UUID to normalize to.
    pub fn find_slug_depends_on(&self, branch: &str) -> Result<Vec<(String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT td.ticket_id, td.depends_on_id, t.id as target_id \
         FROM ticket_dependencies td \
         JOIN tickets t ON t.slug = td.depends_on_id AND t.branch = td.branch \
         WHERE td.branch=?1",
        )?;
        let rows: Vec<(String, String, String)> = stmt
            .query_map(params![branch], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows
            .into_iter()
            .filter(|(_, dep_id, target_id)| !looks_like_uuid(dep_id) && looks_like_uuid(target_id))
            .map(|(ticket_id, dep_id, _)| (ticket_id, dep_id))
            .collect())
    }
}
