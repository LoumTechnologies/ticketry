use chrono::DateTime;
use rusqlite::{params, types::Value, Connection};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use tracing::info;
use uuid::Uuid;

use crate::{
    error::{Error, Result},
    ticket::{AcItem, Priority, Ticket},
};

// parser is used only by reindex_branch; import inline to avoid coupling
// at the top of every file that uses db.
use crate::parser;

pub struct Database {
    conn: Connection,
}

/// Comparison operator for field filters.
#[derive(Debug, Clone, PartialEq)]
pub enum FilterOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// A filter on a ticket field — either a core column (status, title, priority, etc.)
/// or an arbitrary YAML frontmatter field (stored as JSON in `extra_json`).
#[derive(Debug, Clone)]
pub struct FieldFilter {
    pub key: String,
    pub op: FilterOp,
    pub value: String,
}

/// Sort specification for a field (core or extra).
#[derive(Debug, Clone)]
pub struct SortSpec {
    pub key: String,
    pub desc: bool,
}

/// Core ticket columns that can be filtered directly (not via extra_json).
const CORE_COLUMNS: &[&str] = &[
    "id",
    "slug",
    "status",
    "title",
    "assignee",
    "priority",
    "ticket_type",
];

impl FieldFilter {
    /// Parse a filter expression like `"effort<=3"`, `"status=done"`, `"priority>=high"`.
    pub fn parse(expr: &str) -> Result<Self> {
        let (key, op, value) = if let Some(pos) = expr.find("<=") {
            (&expr[..pos], FilterOp::Le, &expr[pos + 2..])
        } else if let Some(pos) = expr.find(">=") {
            (&expr[..pos], FilterOp::Ge, &expr[pos + 2..])
        } else if let Some(pos) = expr.find("!=") {
            (&expr[..pos], FilterOp::Ne, &expr[pos + 2..])
        } else if let Some(pos) = expr.find("<>") {
            (&expr[..pos], FilterOp::Ne, &expr[pos + 2..])
        } else if let Some(pos) = expr.find('<') {
            (&expr[..pos], FilterOp::Lt, &expr[pos + 1..])
        } else if let Some(pos) = expr.find('>') {
            (&expr[..pos], FilterOp::Gt, &expr[pos + 1..])
        } else if let Some(pos) = expr.find('=') {
            (&expr[..pos], FilterOp::Eq, &expr[pos + 1..])
        } else {
            return Err(Error::Parse(format!(
                "Invalid filter '{}': expected key=value, key<=value, etc.",
                expr
            )));
        };
        if key.is_empty() || value.is_empty() {
            return Err(Error::Parse(format!(
                "Invalid filter '{}': key and value must not be empty",
                expr
            )));
        }
        Ok(FieldFilter {
            key: key.to_string(),
            op,
            value: value.to_string(),
        })
    }

    /// Returns `true` if this field is a core column (not an extra JSON field).
    pub fn is_core(&self) -> bool {
        CORE_COLUMNS.contains(&self.key.as_str())
    }

    /// Build the SQL expression for this filter.
    /// Returns the SQL fragment and the parameter value.
    pub fn to_sql(&self, param_idx: usize) -> (String, Value) {
        let param = format!("?{}", param_idx);
        let lhs = if self.is_core() {
            format!("t.{}", self.key)
        } else {
            format!("json_extract(t.extra_json, '$.{}')", self.key)
        };
        let sql = match &self.op {
            FilterOp::Eq => format!("{} = {}", lhs, param),
            FilterOp::Ne => format!("({} != {} OR {} IS NULL)", lhs, param, lhs),
            FilterOp::Lt => format!("CAST({} AS REAL) < CAST({} AS REAL)", lhs, param),
            FilterOp::Le => format!("CAST({} AS REAL) <= CAST({} AS REAL)", lhs, param),
            FilterOp::Gt => format!("CAST({} AS REAL) > CAST({} AS REAL)", lhs, param),
            FilterOp::Ge => format!("CAST({} AS REAL) >= CAST({} AS REAL)", lhs, param),
        };
        (sql, Value::Text(self.value.clone()))
    }
}

impl SortSpec {
    /// Parse a sort expression like `"priority"` or `"-effort"` (descending).
    pub fn parse(expr: &str) -> Self {
        if let Some(key) = expr.strip_prefix('-') {
            SortSpec {
                key: key.to_string(),
                desc: true,
            }
        } else {
            SortSpec {
                key: expr.to_string(),
                desc: false,
            }
        }
    }

    /// Returns `true` if this field is a core column.
    pub fn is_core(&self) -> bool {
        CORE_COLUMNS.contains(&self.key.as_str())
    }

    /// Build the ORDER BY expression for this sort spec.
    pub fn to_order_sql(&self) -> String {
        let dir = if self.desc { "DESC" } else { "ASC" };
        if self.is_core() {
            format!("t.{} {} NULLS LAST, t.slug ASC", self.key, dir)
        } else {
            format!(
                "json_extract(t.extra_json, '$.{}') {} NULLS LAST, t.slug ASC",
                self.key, dir
            )
        }
    }
}

#[derive(Debug, Default)]
pub struct TicketFilter {
    /// Internal: filter by branch (not exposed via CLI; queries default to all branches).
    #[doc(hidden)]
    pub branch: Option<String>,
    pub status: Option<String>,
    pub assignee: Option<String>,
    pub milestone_id: Option<String>,
    pub label: Option<String>,
    pub parent_id: Option<String>,
    pub is_milestone: Option<bool>,
    pub ticket_type: Option<String>,
    /// Substring match against title and description (case-insensitive).
    pub search_query: Option<String>,
    /// Field-level filters (core columns or extra JSON fields).
    pub field_filters: Vec<FieldFilter>,
    /// Sort by a field (core column or extra JSON field, e.g. "priority" or "-effort").
    pub sort_by: Option<SortSpec>,
}

/// Resolved slug display information for a branch.
/// Maps IDs to slugs and tracks which slugs are ambiguous (collisions).
#[derive(Debug, Clone)]
pub struct SlugDisplay {
    pub map: std::collections::HashMap<String, String>,
    pub collisions: std::collections::HashSet<String>,
}

impl SlugDisplay {
    /// Resolve a ticket ID to its display form: slug if unique, ID if ambiguous.
    pub fn resolve(&self, id: &str) -> String {
        if let Some(slug) = self.map.get(id) {
            if self.collisions.contains(slug) {
                id.to_string()
            } else {
                slug.clone()
            }
        } else {
            id.to_string()
        }
    }
}

impl Database {
    /// Build a SlugDisplay for a branch: maps ticket IDs to slugs and flags
    /// slugs that are ambiguous (multiple IDs share the same slug).
    pub fn get_slug_display(&self, branch: &str) -> Result<SlugDisplay> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, slug FROM tickets WHERE branch=?1")?;
        let rows = stmt.query_map(params![branch], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut map = std::collections::HashMap::new();
        let mut slug_to_ids: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        for row in rows {
            let (id, slug) = row?;
            slug_to_ids
                .entry(slug.clone())
                .or_default()
                .push(id.clone());
            map.insert(id, slug);
        }
        let collisions: std::collections::HashSet<String> = slug_to_ids
            .into_iter()
            .filter(|(_, ids)| ids.len() > 1)
            .map(|(slug, _)| slug)
            .collect();
        Ok(SlugDisplay { map, collisions })
    }
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS tickets (
                id           TEXT NOT NULL,
                slug         TEXT NOT NULL DEFAULT '',
                branch       TEXT NOT NULL,
                status       TEXT NOT NULL,
                parent_id    TEXT,
                is_milestone INTEGER NOT NULL DEFAULT 0,
                title        TEXT NOT NULL,
                description  TEXT NOT NULL DEFAULT '',
                assignee     TEXT,
                priority     TEXT,
                created_at   TEXT NOT NULL,
                updated_at   TEXT NOT NULL,
                path         TEXT NOT NULL,
                plan         TEXT,
                final_summary TEXT,
                PRIMARY KEY (id, branch)
            );
            CREATE TABLE IF NOT EXISTS ticket_labels (
                ticket_id TEXT NOT NULL,
                branch    TEXT NOT NULL,
                label     TEXT NOT NULL,
                PRIMARY KEY (ticket_id, branch, label)
            );
            CREATE TABLE IF NOT EXISTS ticket_milestones (
                ticket_id    TEXT NOT NULL,
                branch       TEXT NOT NULL,
                milestone_id TEXT NOT NULL,
                PRIMARY KEY (ticket_id, branch, milestone_id)
            );
            CREATE TABLE IF NOT EXISTS ticket_relations (
                source_id     TEXT NOT NULL,
                relation_name TEXT NOT NULL,
                target_id     TEXT NOT NULL,
                branch        TEXT NOT NULL,
                PRIMARY KEY (source_id, relation_name, target_id, branch)
            );
            CREATE INDEX IF NOT EXISTS idx_tickets_status   ON tickets(status);
            CREATE INDEX IF NOT EXISTS idx_tickets_branch   ON tickets(branch);
            CREATE INDEX IF NOT EXISTS idx_tickets_parent   ON tickets(parent_id);
            CREATE INDEX IF NOT EXISTS idx_labels_label     ON ticket_labels(label);
            CREATE INDEX IF NOT EXISTS idx_milestones_ms    ON ticket_milestones(milestone_id);
            CREATE INDEX IF NOT EXISTS idx_relations_source ON ticket_relations(source_id, relation_name, branch);
            CREATE INDEX IF NOT EXISTS idx_relations_target ON ticket_relations(target_id, relation_name, branch);
            CREATE TABLE IF NOT EXISTS ticket_dependencies (
                ticket_id     TEXT NOT NULL,
                branch        TEXT NOT NULL,
                depends_on_id TEXT NOT NULL,
                PRIMARY KEY (ticket_id, branch, depends_on_id)
            );
            CREATE INDEX IF NOT EXISTS idx_deps_ticket  ON ticket_dependencies(ticket_id, branch);
            CREATE INDEX IF NOT EXISTS idx_deps_depends ON ticket_dependencies(depends_on_id, branch);
            CREATE TABLE IF NOT EXISTS ticket_ac (
                ticket_id TEXT    NOT NULL,
                branch    TEXT    NOT NULL,
                position  INTEGER NOT NULL,
                text      TEXT    NOT NULL,
                done      INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (ticket_id, branch, position)
            );
            CREATE TABLE IF NOT EXISTS ticket_notes (
                ticket_id TEXT    NOT NULL,
                branch    TEXT    NOT NULL,
                position  INTEGER NOT NULL,
                text      TEXT    NOT NULL,
                PRIMARY KEY (ticket_id, branch, position)
            );
            CREATE TABLE IF NOT EXISTS ticket_refs (
                ticket_id TEXT    NOT NULL,
                branch    TEXT    NOT NULL,
                position  INTEGER NOT NULL,
                ref_text  TEXT    NOT NULL,
                PRIMARY KEY (ticket_id, branch, position)
            );
            CREATE TABLE IF NOT EXISTS branch_index_state (
                branch   TEXT NOT NULL PRIMARY KEY,
                tip_oid  TEXT NOT NULL
            );
            ",
        )?;
        // Migrate existing databases that predate the plan/final_summary columns.
        self.add_column_if_missing("tickets", "plan", "TEXT")?;
        self.add_column_if_missing("tickets", "final_summary", "TEXT")?;
        // Migrate for slug column (added for UUID/slug scheme).
        self.add_column_if_missing("tickets", "slug", "TEXT")?;
        // Migrate for extra_json column (arbitrary YAML frontmatter fields).
        self.add_column_if_missing("tickets", "extra_json", "TEXT")?;
        // Migrate for ticket_type column (ticket categorization).
        self.add_column_if_missing("tickets", "ticket_type", "TEXT")?;
        Ok(())
    }

    fn add_column_if_missing(&self, table: &str, column: &str, col_type: &str) -> Result<()> {
        let result = self.conn.execute(
            &format!("ALTER TABLE {table} ADD COLUMN {column} {col_type}"),
            [],
        );
        match result {
            Ok(_) => Ok(()),
            Err(rusqlite::Error::SqliteFailure(_, Some(ref msg)))
                if msg.contains("duplicate column name") =>
            {
                Ok(())
            }
            Err(e) => Err(e.into()),
        }
    }

    pub fn upsert_ticket(&self, ticket: &Ticket) -> Result<()> {
        let extra_json = if ticket.extra.is_empty() {
            None
        } else {
            Some(serde_json::to_string(&ticket.extra)?)
        };
        self.conn.execute(
            "INSERT OR REPLACE INTO tickets
             (id, slug, branch, status, parent_id, is_milestone, title, description,
              assignee, priority, created_at, updated_at, path, plan, final_summary, extra_json, ticket_type)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
            params![
                ticket.id,
                ticket.slug,
                ticket.branch,
                ticket.status,
                ticket.parent_id,
                ticket.is_milestone as i32,
                ticket.title,
                ticket.description,
                ticket.assignee,
                ticket.priority.as_ref().map(|p| p.to_string()),
                ticket.created_at.to_rfc3339(),
                ticket.updated_at.to_rfc3339(),
                ticket.path.to_string_lossy().as_ref(),
                ticket.plan,
                ticket.final_summary,
                extra_json,
                &ticket.ticket_type,
            ],
        )?;

        self.conn.execute(
            "DELETE FROM ticket_labels WHERE ticket_id=?1 AND branch=?2",
            params![ticket.id, ticket.branch],
        )?;
        for label in &ticket.labels {
            self.conn.execute(
                "INSERT INTO ticket_labels (ticket_id, branch, label) VALUES (?1,?2,?3)",
                params![ticket.id, ticket.branch, label],
            )?;
        }

        self.conn.execute(
            "DELETE FROM ticket_milestones WHERE ticket_id=?1 AND branch=?2",
            params![ticket.id, ticket.branch],
        )?;
        let milestone_ids: Vec<&String> = if !ticket.milestones.is_empty() {
            ticket.milestones.iter().collect()
        } else {
            ticket
                .relations
                .get("contains")
                .map(|v| v.iter().collect())
                .unwrap_or_default()
        };
        for ms in milestone_ids {
            self.conn.execute(
                "INSERT INTO ticket_milestones (ticket_id, branch, milestone_id) VALUES (?1,?2,?3)",
                params![ticket.id, ticket.branch, ms],
            )?;
        }

        // Relations: the `relations` map lives on the contained ticket (the
        // target); each entry maps a relation name to its source/container IDs.
        // The row stored is (source_id, relation_name, target_id=ticket.id).
        // We key the DELETE by target_id so re-upserting a ticket replaces only
        // the relation edges it owns.
        self.conn.execute(
            "DELETE FROM ticket_relations WHERE target_id=?1 AND branch=?2",
            params![ticket.id, ticket.branch],
        )?;
        for (relation_name, source_ids) in &ticket.relations {
            for source_id in source_ids {
                self.conn.execute(
                    "INSERT OR IGNORE INTO ticket_relations (source_id, relation_name, target_id, branch) VALUES (?1,?2,?3,?4)",
                    params![source_id, relation_name, ticket.id, ticket.branch],
                )?;
            }
        }

        self.conn.execute(
            "DELETE FROM ticket_dependencies WHERE ticket_id=?1 AND branch=?2",
            params![ticket.id, ticket.branch],
        )?;
        for dep in &ticket.depends_on {
            self.conn.execute(
                "INSERT INTO ticket_dependencies (ticket_id, branch, depends_on_id) VALUES (?1,?2,?3)",
                params![ticket.id, ticket.branch, dep],
            )?;
        }

        self.conn.execute(
            "DELETE FROM ticket_ac WHERE ticket_id=?1 AND branch=?2",
            params![ticket.id, ticket.branch],
        )?;
        for (i, ac) in ticket.acceptance_criteria.iter().enumerate() {
            self.conn.execute(
                "INSERT INTO ticket_ac (ticket_id, branch, position, text, done) VALUES (?1,?2,?3,?4,?5)",
                params![ticket.id, ticket.branch, i as i64, ac.text, ac.done as i32],
            )?;
        }

        self.conn.execute(
            "DELETE FROM ticket_notes WHERE ticket_id=?1 AND branch=?2",
            params![ticket.id, ticket.branch],
        )?;
        for (i, note) in ticket.notes.iter().enumerate() {
            self.conn.execute(
                "INSERT INTO ticket_notes (ticket_id, branch, position, text) VALUES (?1,?2,?3,?4)",
                params![ticket.id, ticket.branch, i as i64, note],
            )?;
        }

        self.conn.execute(
            "DELETE FROM ticket_refs WHERE ticket_id=?1 AND branch=?2",
            params![ticket.id, ticket.branch],
        )?;
        for (i, r) in ticket.references.iter().enumerate() {
            self.conn.execute(
                "INSERT INTO ticket_refs (ticket_id, branch, position, ref_text) VALUES (?1,?2,?3,?4)",
                params![ticket.id, ticket.branch, i as i64, r],
            )?;
        }

        Ok(())
    }

    pub fn delete_ticket(&self, id: &str, branch: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM tickets WHERE id=?1 AND branch=?2",
            params![id, branch],
        )?;
        for table in &[
            "ticket_labels",
            "ticket_milestones",
            "ticket_dependencies",
            "ticket_ac",
            "ticket_notes",
            "ticket_refs",
        ] {
            self.conn.execute(
                &format!("DELETE FROM {table} WHERE ticket_id=?1 AND branch=?2"),
                params![id, branch],
            )?;
        }
        // ticket_relations uses source_id/target_id rather than ticket_id; drop
        // every edge where this ticket is either endpoint.
        self.conn.execute(
            "DELETE FROM ticket_relations WHERE (source_id=?1 OR target_id=?1) AND branch=?2",
            params![id, branch],
        )?;
        Ok(())
    }

    pub fn clear_branch(&self, branch: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM tickets WHERE branch=?1", params![branch])?;
        for table in &[
            "ticket_labels",
            "ticket_milestones",
            "ticket_dependencies",
            "ticket_ac",
            "ticket_notes",
            "ticket_refs",
        ] {
            self.conn.execute(
                &format!("DELETE FROM {table} WHERE branch=?1"),
                params![branch],
            )?;
        }
        self.conn.execute(
            "DELETE FROM ticket_relations WHERE branch=?1",
            params![branch],
        )?;
        Ok(())
    }

    /// Return the branch tip OID recorded at the last successful index of
    /// `branch`, or `None` if the branch has never been indexed.
    pub fn get_indexed_tip(&self, branch: &str) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT tip_oid FROM branch_index_state WHERE branch=?1")?;
        let mut rows = stmt.query(params![branch])?;
        match rows.next()? {
            Some(row) => Ok(Some(row.get(0)?)),
            None => Ok(None),
        }
    }

    /// Record `tip_oid` as the last-indexed tip for `branch`.
    pub fn set_indexed_tip(&self, branch: &str, tip_oid: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO branch_index_state (branch, tip_oid) VALUES (?1, ?2)
             ON CONFLICT(branch) DO UPDATE SET tip_oid=excluded.tip_oid",
            params![branch, tip_oid],
        )?;
        Ok(())
    }

    /// Drop the recorded tip for `branch` (e.g. after the branch is deleted),
    /// forcing a full re-read next time it is indexed.
    pub fn clear_indexed_tip(&self, branch: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM branch_index_state WHERE branch=?1",
            params![branch],
        )?;
        Ok(())
    }

    /// List every branch currently present in the index (from the tickets
    /// table), regardless of whether its tip has been recorded.
    pub fn indexed_branches(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT DISTINCT branch FROM tickets")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_ticket(&self, id: &str, branch: &str) -> Result<Ticket> {
        let mut tickets = self.query_tickets(&TicketFilter::default())?;
        tickets.retain(|t| t.id == id && t.branch == branch);
        let mut ticket = tickets
            .into_iter()
            .next()
            .ok_or_else(|| crate::error::Error::NotFound(format!("{id}@{branch}")))?;
        self.enrich_ticket(&mut ticket)?;
        Ok(ticket)
    }

    /// Load acceptance_criteria, notes, and references from their dedicated tables.
    /// Called only for full ticket detail (not list views).
    pub fn enrich_ticket(&self, ticket: &mut Ticket) -> Result<()> {
        let mut stmt = self.conn.prepare(
            "SELECT text, done FROM ticket_ac WHERE ticket_id=?1 AND branch=?2 ORDER BY position",
        )?;
        ticket.acceptance_criteria = stmt
            .query_map(params![ticket.id, ticket.branch], |row| {
                Ok(AcItem {
                    text: row.get(0)?,
                    done: row.get::<_, i32>(1)? != 0,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();

        let mut stmt = self.conn.prepare(
            "SELECT text FROM ticket_notes WHERE ticket_id=?1 AND branch=?2 ORDER BY position",
        )?;
        ticket.notes = stmt
            .query_map(params![ticket.id, ticket.branch], |row| {
                row.get::<_, String>(0)
            })?
            .filter_map(|r| r.ok())
            .collect();

        let mut stmt = self.conn.prepare(
            "SELECT ref_text FROM ticket_refs WHERE ticket_id=?1 AND branch=?2 ORDER BY position",
        )?;
        ticket.references = stmt
            .query_map(params![ticket.id, ticket.branch], |row| {
                row.get::<_, String>(0)
            })?
            .filter_map(|r| r.ok())
            .collect();

        Ok(())
    }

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

        let sql = format!(
            "SELECT t.id, t.slug, t.branch, t.status, t.parent_id, t.is_milestone,
                    t.title, t.description, t.assignee, t.priority,
                    t.created_at, t.updated_at, t.path,
                    t.plan, t.final_summary, t.extra_json, t.ticket_type,
                    GROUP_CONCAT(DISTINCT tl.label)         AS labels,
                    GROUP_CONCAT(DISTINCT tm.milestone_id)  AS milestone_ids,
                    GROUP_CONCAT(DISTINCT td.depends_on_id) AS dep_ids
             FROM tickets t
             LEFT JOIN ticket_labels tl       ON tl.ticket_id=t.id AND tl.branch=t.branch
             LEFT JOIN ticket_milestones tm   ON tm.ticket_id=t.id AND tm.branch=t.branch
             LEFT JOIN ticket_dependencies td ON td.ticket_id=t.id AND td.branch=t.branch
             WHERE {where_clause}
             GROUP BY t.id, t.branch
             ORDER BY {order_by}"
        );

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |row| {
            let priority_str: Option<String> = row.get(9)?;
            let priority = priority_str.and_then(|s| s.parse::<Priority>().ok());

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

            let created_at = DateTime::parse_from_rfc3339(&created_str)
                .map(|d| d.with_timezone(&chrono::Utc))
                .unwrap_or_else(|_| chrono::Utc::now());
            let updated_at = DateTime::parse_from_rfc3339(&updated_str)
                .map(|d| d.with_timezone(&chrono::Utc))
                .unwrap_or_else(|_| chrono::Utc::now());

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
                    .map(|s| s.split(',').map(str::to_string).collect())
                    .unwrap_or_default(),
                milestones: ms_str
                    .map(|s| s.split(',').map(str::to_string).collect())
                    .unwrap_or_default(),
                // Populated below by load_relations_into.
                relations: std::collections::BTreeMap::new(),
                depends_on: dep_str
                    .map(|s| s.split(',').map(str::to_string).collect())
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

    /// Return the target IDs related to `ticket_id` as a source under
    /// `relation_name` on `branch`. For the `contains` relation this answers
    /// "what does this container hold?". Results are sorted for determinism.
    pub fn get_relations(
        &self,
        ticket_id: &str,
        relation_name: &str,
        branch: &str,
    ) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT target_id FROM ticket_relations
             WHERE source_id=?1 AND relation_name=?2 AND branch=?3
             ORDER BY target_id",
        )?;
        let rows = stmt.query_map(params![ticket_id, relation_name, branch], |row| row.get(0))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Return the source/container IDs that relate to `ticket_id` as a target
    /// under `relation_name` on `branch`. For the `contains` relation this
    /// answers "which containers hold this ticket?" — mirroring `milestones`.
    /// Results are sorted for determinism.
    pub fn get_relation_sources(
        &self,
        ticket_id: &str,
        relation_name: &str,
        branch: &str,
    ) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT source_id FROM ticket_relations
             WHERE target_id=?1 AND relation_name=?2 AND branch=?3
             ORDER BY source_id",
        )?;
        let rows = stmt.query_map(params![ticket_id, relation_name, branch], |row| row.get(0))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Populate the `relations` map (relation name → source/container IDs) on
    /// each ticket from `ticket_relations`. The map mirrors the frontmatter
    /// representation: it lives on the contained ticket (the target).
    fn load_relations_into(&self, tickets: &mut [Ticket]) -> Result<()> {
        for ticket in tickets.iter_mut() {
            let mut stmt = self.conn.prepare(
                "SELECT relation_name, source_id FROM ticket_relations
                 WHERE target_id=?1 AND branch=?2
                 ORDER BY relation_name, source_id",
            )?;
            let rows = stmt.query_map(params![ticket.id, ticket.branch], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            let mut map: std::collections::BTreeMap<String, Vec<String>> =
                std::collections::BTreeMap::new();
            for row in rows {
                let (name, source) = row?;
                map.entry(name).or_default().push(source);
            }
            ticket.relations = map;
        }
        Ok(())
    }

    /// Load all dependency edges for a branch as an adjacency map.
    fn load_all_deps(&self, branch: &str) -> Result<HashMap<String, Vec<String>>> {
        let mut stmt = self
            .conn
            .prepare("SELECT ticket_id, depends_on_id FROM ticket_dependencies WHERE branch=?1")?;
        let rows = stmt.query_map(params![branch], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut map: HashMap<String, Vec<String>> = HashMap::new();
        for row in rows {
            let (tid, dep) = row?;
            map.entry(tid).or_default().push(dep);
        }
        Ok(map)
    }

    /// Returns the cycle path (e.g. ["task-1","task-2","task-1"]) if adding
    /// the proposed edges `from_id → new_deps` would introduce a cycle, or
    /// `None` if the resulting graph is still acyclic.
    pub fn check_would_create_cycle(
        &self,
        branch: &str,
        from_id: &str,
        new_deps: &[String],
    ) -> Result<Option<Vec<String>>> {
        let mut all_deps = self.load_all_deps(branch)?;
        all_deps
            .entry(from_id.to_string())
            .or_default()
            .extend(new_deps.iter().cloned());
        let path = find_cycle_path(&all_deps, from_id);
        Ok(path)
    }

    /// Resolve a mix of dependency references (slugs or UUIDs) to canonical UUIDs.
    /// Each entry in `dep_refs` is looked up: if it matches a ticket's slug on the
    /// branch, it's replaced with that ticket's UUID. UUIDs and UUID-like strings
    /// pass through unchanged. Entries that look like slugs (no dashes in UUID
    /// positions) but don't match any known slug are silently dropped.
    pub fn resolve_dependency_ids(&self, branch: &str, dep_refs: &[String]) -> Result<Vec<String>> {
        if dep_refs.is_empty() {
            return Ok(vec![]);
        }
        // Fetch all (id, slug) pairs for the branch once.
        let mut stmt = self
            .conn
            .prepare("SELECT id, slug FROM tickets WHERE branch=?1")?;
        let rows = stmt.query_map(params![branch], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        // slug_to_id: maps slug → UUID only when the slug is unique.
        // colliding_slugs: slugs that map to more than one UUID (don't resolve).
        let mut slug_to_id: HashMap<String, String> = HashMap::new();
        let mut colliding_slugs: HashSet<String> = HashSet::new();
        for row in rows {
            let (id, slug) = row?;
            if let Some(prev) = slug_to_id.insert(slug.clone(), id) {
                // Collision: slug already mapped to a different UUID.
                colliding_slugs.insert(slug.clone());
                // Put back the previous entry so we notice if there are >2.
                slug_to_id.insert(slug.clone(), prev);
            }
        }
        let mut resolved = Vec::with_capacity(dep_refs.len());
        for dep in dep_refs {
            if looks_like_uuid(dep) {
                // Already a UUID (or UUID-like) — pass through unchanged.
                resolved.push(dep.clone());
            } else if colliding_slugs.contains(dep) {
                // Ambiguous slug — keep as-is and let the SQL OR-clause handle it.
                resolved.push(dep.clone());
            } else if let Some(id) = slug_to_id.get(dep) {
                // Unique slug — resolve to UUID.
                resolved.push(id.clone());
            }
            // else: stale slug reference — silently drop.
        }
        Ok(resolved)
    }

    /// Read a ticket file, resolve any slug-based `depends_on` entries to UUIDs,
    /// and rewrite the frontmatter if changes were made. Returns `true` if the
    /// file was modified.
    pub fn normalize_depends_on_in_frontmatter(&self, branch: &str, path: &Path) -> Result<bool> {
        let content = std::fs::read_to_string(path)?;
        let (mut fm, description) = parser::split_frontmatter(&content)?;
        if fm.depends_on.is_empty() {
            return Ok(false);
        }
        let resolved = self.resolve_dependency_ids(branch, &fm.depends_on)?;
        if resolved == fm.depends_on {
            return Ok(false);
        }
        info!(
            "slug-or-uuid mismatch in depends_on for {}: {:?} → {:?}",
            path.display(),
            fm.depends_on,
            resolved
        );
        fm.depends_on = resolved;
        let yaml = serde_yaml::to_string(&fm)?;
        let new_content = if description.is_empty() {
            format!("---\n{yaml}---\n")
        } else {
            format!("---\n{yaml}---\n\n{description}")
        };
        std::fs::write(path, new_content)?;
        Ok(true)
    }

    /// Compute the next child slug for a given parent by scanning the DB.
    /// Looks up the parent's slug first, then finds children with pattern `{parent_slug}.N`.
    pub fn next_child_id(&self, parent_id: &str, branch: &str) -> Result<String> {
        // Get parent slug from parent ticket
        let mut stmt = self
            .conn
            .prepare("SELECT slug FROM tickets WHERE id=?1 AND branch=?2")?;
        let parent_slug: String = stmt
            .query_map(params![parent_id, branch], |row| row.get(0))?
            .filter_map(|r| r.ok())
            .next()
            .ok_or_else(|| {
                crate::error::Error::NotFound(format!(
                    "Parent ticket '{parent_id}' not found on branch '{branch}'"
                ))
            })?;

        let pattern = format!("{parent_slug}.%");
        let child_slugs = self.get_slugs_matching(branch, &pattern)?;

        let prefix = format!("{parent_slug}.");
        let max = child_slugs
            .iter()
            .filter_map(|s| {
                let suffix = s.strip_prefix(&prefix)?;
                // Only direct children (no further dots)
                if suffix.contains('.') {
                    return None;
                }
                suffix.parse::<u32>().ok()
            })
            .max()
            .unwrap_or(0);
        Ok(format!("{}.{}", parent_slug, max + 1))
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
        Ok(rows.filter_map(|r| r.ok()).collect())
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
        Ok(rows.filter_map(|r| r.ok()).collect())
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
        Ok(rows.filter_map(|r| r.ok()).collect())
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

    /// Returns the set of ticket IDs that are either directly involved in a
    /// cycle or are hierarchical descendants of a ticket in a cycle.
    pub fn find_cycle_ids_and_affected(&self, branch: &str) -> Result<HashSet<String>> {
        let all_deps = self.load_all_deps(branch)?;
        let mut direct: HashSet<String> = HashSet::new();
        for node in all_deps.keys() {
            let mut seen = HashSet::new();
            seen.insert(node.clone());
            if can_reach(&all_deps, node, node, &mut seen) {
                direct.insert(node.clone());
            }
        }
        if direct.is_empty() {
            return Ok(direct);
        }
        // Pull all ticket IDs for the branch to find hierarchical descendants.
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM tickets WHERE branch=?1")?;
        let ids: Vec<String> = stmt
            .query_map(params![branch], |row| row.get(0))?
            .filter_map(|r| r.ok())
            .collect();

        let mut affected = direct.clone();
        for id in &ids {
            if affected.contains(id) {
                continue;
            }
            for ancestor in ancestor_ids(id) {
                if direct.contains(&ancestor) {
                    affected.insert(id.clone());
                    break;
                }
            }
        }
        Ok(affected)
    }

    /// Re-index all `*.task.md` / `*.milestone.md` files in `repo_root` for `branch`.
    ///
    /// The entire operation runs inside a SQLite SAVEPOINT so that a partial failure
    /// (e.g. "database is locked" mid-insert) rolls back to the pre-call state instead
    /// of leaving the DB empty after `clear_branch` succeeded.
    pub fn reindex_branch(&self, repo_root: &Path, branch: &str) -> Result<usize> {
        self.conn.execute_batch("SAVEPOINT reindex")?;
        let result = self.do_reindex(repo_root, branch);
        if result.is_ok() {
            let _ = self.conn.execute_batch("RELEASE SAVEPOINT reindex");
        } else {
            let _ = self.conn.execute_batch("ROLLBACK TO SAVEPOINT reindex");
        }
        result
    }

    fn do_reindex(&self, repo_root: &Path, branch: &str) -> Result<usize> {
        self.clear_branch(branch)?;

        // Pre-pass: upgrade tickets with slug-based IDs to UUID format.
        // Agents sometimes create tickets manually without ticketry CLI/MCP.
        let paths = parser::scan_repo(repo_root)?;
        for path in &paths {
            if upgrade_slug_id_to_uuid(path)? {
                info!("upgraded slug-id ticket to UUID: {}", path.display());
            }
        }

        // Pass 1: upsert all tickets so the dependency graph is complete.
        let mut count = 0;
        let mut ticket_paths: Vec<PathBuf> = Vec::new();
        for path in &paths {
            if let Ok(ticket) = parser::parse_ticket_file(path, branch) {
                self.upsert_ticket(&ticket)?;
                count += 1;
                ticket_paths.push(path.clone());
            }
        }
        // Pass 2: normalize depends_on slugs → UUIDs now that all tickets
        // are indexed and slug collisions are fully known.
        for path in &ticket_paths {
            if self.normalize_depends_on_in_frontmatter(branch, path)? {
                // Re-parse and re-upsert so that ticket_dependencies
                // reflects the normalized UUIDs, not the old slugs.
                if let Ok(ticket) = parser::parse_ticket_file(path, branch) {
                    self.upsert_ticket(&ticket)?;
                }
            }
        }
        Ok(count)
    }

    /// Auto-derive parent and milestone states after a child ticket is set to "done".
    /// Returns (auto_closed_parent_ids, auto_closed_milestone_ids).
    /// Does nothing if the ticket is not in "done" status.
    /// The `config` is used to determine which statuses count as "terminal" for
    /// sibling checks (generalises the old "done || archived" hardcode).
    pub fn auto_derive_parent_and_milestone(
        &self,
        branch: &str,
        ticket_id: &str,
        config: &crate::Config,
    ) -> Result<(Vec<String>, Vec<String>)> {
        let ticket = match self.get_ticket(ticket_id, branch) {
            Ok(t) => t,
            Err(_) => return Ok((vec![], vec![])),
        };

        if ticket.status != "done" {
            return Ok((vec![], vec![]));
        }

        let parent_ids = self.parents_to_auto_close(branch, ticket_id, config)?;
        let milestone_ids = self.milestones_to_auto_close(branch, ticket_id, config)?;

        for pid in &parent_ids {
            let parent = self.get_ticket(pid, branch)?;
            parser::set_status_in_frontmatter(&parent.path, "done")?;
            let updated = parser::parse_ticket_file(&parent.path, branch)?;
            self.upsert_ticket(&updated)?;
        }
        for mid in &milestone_ids {
            let milestone = self.get_ticket(mid, branch)?;
            parser::set_status_in_frontmatter(&milestone.path, "done")?;
            let updated = parser::parse_ticket_file(&milestone.path, branch)?;
            self.upsert_ticket(&updated)?;
        }

        Ok((parent_ids, milestone_ids))
    }

    /// Return parent ticket IDs that should be auto-closed after `ticket_id` becomes
    /// `done`. Recurses upward when a parent is already `done`. Does not write files.
    pub fn parents_to_auto_close(
        &self,
        branch: &str,
        ticket_id: &str,
        config: &crate::Config,
    ) -> Result<Vec<String>> {
        self.collect_parents_to_auto_close(branch, ticket_id, config)
    }

    /// Return milestone IDs that should be auto-closed after `ticket_id` becomes
    /// `done`. Does not write files.
    pub fn milestones_to_auto_close(
        &self,
        branch: &str,
        ticket_id: &str,
        config: &crate::Config,
    ) -> Result<Vec<String>> {
        self.collect_milestones_to_auto_close(branch, ticket_id, config)
    }

    /// Check if all children of a ticket's parent are done. If so, include the parent
    /// and recurse upward. Returns the IDs of all parents that should be auto-closed.
    fn collect_parents_to_auto_close(
        &self,
        branch: &str,
        ticket_id: &str,
        config: &crate::Config,
    ) -> Result<Vec<String>> {
        let mut closed = Vec::new();
        let ticket = match self.get_ticket(ticket_id, branch) {
            Ok(t) => t,
            Err(_) => return Ok(closed),
        };

        let parent_id = match &ticket.parent_id {
            Some(pid) => pid.clone(),
            None => return Ok(closed),
        };

        // Get the parent ticket.
        let parent = match self.get_ticket(&parent_id, branch) {
            Ok(p) => p,
            Err(_) => return Ok(closed),
        };

        // If parent is already terminal (closed), skip (but still recurse upward).
        if config.is_terminal_status(&parent.status) {
            let upper = self.collect_parents_to_auto_close(branch, &parent_id, config)?;
            closed.extend(upper);
            return Ok(closed);
        }

        // Get all children of the parent.
        let children = self.query_tickets(&TicketFilter {
            branch: Some(branch.to_string()),
            parent_id: Some(parent_id.clone()),
            ..Default::default()
        })?;

        // Terminal statuses (from config) count as closed for roll-up.
        let all_done = !children.is_empty()
            && children
                .iter()
                .all(|c| config.is_terminal_status(&c.status));

        if all_done {
            closed.push(parent_id.clone());
            let upper = self.collect_parents_to_auto_close(branch, &parent_id, config)?;
            closed.extend(upper);
        }

        Ok(closed)
    }

    /// Check all milestones the ticket belongs to. For each, if all tickets
    /// in that milestone are done, include the milestone ID.
    fn collect_milestones_to_auto_close(
        &self,
        branch: &str,
        ticket_id: &str,
        config: &crate::Config,
    ) -> Result<Vec<String>> {
        let mut closed = Vec::new();
        let ticket = match self.get_ticket(ticket_id, branch) {
            Ok(t) => t,
            Err(_) => return Ok(closed),
        };

        for ms_id in &ticket.milestones {
            // Get the milestone ticket.
            let milestone = match self.get_ticket(ms_id, branch) {
                Ok(m) if m.is_milestone => m,
                _ => continue,
            };

            if config.is_terminal_status(&milestone.status) {
                continue;
            }

            // Get all tickets in this milestone.
            let tickets_in_ms = self.query_tickets(&TicketFilter {
                branch: Some(branch.to_string()),
                milestone_id: Some(ms_id.clone()),
                is_milestone: Some(false),
                ..Default::default()
            })?;

            let all_done = !tickets_in_ms.is_empty()
                && tickets_in_ms
                    .iter()
                    .all(|t| config.is_terminal_status(&t.status));

            if all_done {
                closed.push(ms_id.clone());
            }
        }

        Ok(closed)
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

        let mut sql = format!(
            "SELECT t.id, t.slug, t.branch, t.status, t.parent_id, t.is_milestone,
                    t.title, t.description, t.assignee, t.priority,
                    t.created_at, t.updated_at, t.path,
                    t.plan, t.final_summary, t.extra_json, t.ticket_type,
                    GROUP_CONCAT(DISTINCT tl.label)         AS labels,
                    GROUP_CONCAT(DISTINCT tm.milestone_id)  AS milestone_ids,
                    GROUP_CONCAT(DISTINCT td2.depends_on_id) AS dep_ids
             FROM tickets t
             LEFT JOIN ticket_labels tl       ON tl.ticket_id=t.id AND tl.branch=t.branch
             LEFT JOIN ticket_milestones tm   ON tm.ticket_id=t.id AND tm.branch=t.branch
             LEFT JOIN ticket_dependencies td2 ON td2.ticket_id=t.id AND td2.branch=t.branch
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
        sql.push_str(&format!(" GROUP BY t.id, t.branch ORDER BY {}", order));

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

        let mut sql = format!(
            "SELECT t.id, t.slug, t.branch, t.status, t.parent_id, t.is_milestone,
                    t.title, t.description, t.assignee, t.priority,
                    t.created_at, t.updated_at, t.path,
                    t.plan, t.final_summary, t.extra_json, t.ticket_type,
                    GROUP_CONCAT(DISTINCT tl.label)         AS labels,
                    GROUP_CONCAT(DISTINCT tm.milestone_id)  AS milestone_ids,
                    GROUP_CONCAT(DISTINCT td.depends_on_id) AS dep_ids
             FROM tickets t
             LEFT JOIN ticket_labels tl       ON tl.ticket_id=t.id AND tl.branch=t.branch
             LEFT JOIN ticket_milestones tm   ON tm.ticket_id=t.id AND tm.branch=t.branch
             LEFT JOIN ticket_dependencies td ON td.ticket_id=t.id AND td.branch=t.branch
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
        sql.push_str(&format!(" GROUP BY t.id, t.branch ORDER BY {}", order));

        self.query_tickets_raw(&sql, &params_vec)
    }

    /// Execute a raw SELECT that returns ticket rows, using the same column layout
    /// as query_tickets. Internal helper for query_unblocked/query_blocked.
    fn query_tickets_raw(&self, sql: &str, params: &[Value]) -> Result<Vec<Ticket>> {
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |row| {
            let priority_str: Option<String> = row.get(9)?;
            let priority = priority_str.and_then(|s| s.parse::<Priority>().ok());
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
            let created_at = DateTime::parse_from_rfc3339(&created_str)
                .map(|d| d.with_timezone(&chrono::Utc))
                .unwrap_or_else(|_| chrono::Utc::now());
            let updated_at = DateTime::parse_from_rfc3339(&updated_str)
                .map(|d| d.with_timezone(&chrono::Utc))
                .unwrap_or_else(|_| chrono::Utc::now());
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
                    .map(|s| s.split(',').map(str::to_string).collect())
                    .unwrap_or_default(),
                milestones: ms_str
                    .map(|s| s.split(',').map(str::to_string).collect())
                    .unwrap_or_default(),
                relations: std::collections::BTreeMap::new(),
                depends_on: dep_str
                    .map(|s| s.split(',').map(str::to_string).collect())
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
        Ok(rows.find_map(|r| r.ok()))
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
        Ok(rows.filter_map(|r| r.ok()).collect())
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
        Ok(rows.filter_map(|r| r.ok()).collect())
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
            .filter_map(|r| r.ok())
            .collect();
        Ok(rows
            .into_iter()
            .filter(|(_, dep_id, target_id)| !looks_like_uuid(dep_id) && looks_like_uuid(target_id))
            .map(|(ticket_id, dep_id, _)| (ticket_id, dep_id))
            .collect())
    }
}

// ── Cycle detection helpers (free functions) ─────────────────────────────────

/// True if `target` is reachable from `start` following `deps` edges.
/// `seen` must contain `start` on entry to break existing cycles.
fn can_reach(
    deps: &HashMap<String, Vec<String>>,
    start: &str,
    target: &str,
    seen: &mut HashSet<String>,
) -> bool {
    for next in deps.get(start).into_iter().flatten() {
        if next == target {
            return true;
        }
        if seen.insert(next.clone()) && can_reach(deps, next, target, seen) {
            return true;
        }
    }
    false
}

/// Returns a cycle path starting and ending at `from_id`, or `None`.
fn find_cycle_path(deps: &HashMap<String, Vec<String>>, from_id: &str) -> Option<Vec<String>> {
    let mut path = vec![from_id.to_string()];
    let mut seen = HashSet::new();
    seen.insert(from_id.to_string());
    find_cycle_dfs(deps, from_id, from_id, &mut path, &mut seen)
}

fn find_cycle_dfs(
    deps: &HashMap<String, Vec<String>>,
    current: &str,
    target: &str,
    path: &mut Vec<String>,
    seen: &mut HashSet<String>,
) -> Option<Vec<String>> {
    for next in deps.get(current).into_iter().flatten() {
        if next.as_str() == target {
            let mut cycle = path.clone();
            cycle.push(next.clone());
            return Some(cycle);
        }
        if seen.insert(next.clone()) {
            path.push(next.clone());
            if let Some(cycle) = find_cycle_dfs(deps, next, target, path, seen) {
                return Some(cycle);
            }
            path.pop();
            seen.remove(next.as_str());
        }
    }
    None
}

/// Parent IDs of `id` from nearest to farthest (e.g. task-1.2.3 → ["task-1.2", "task-1"]).
fn ancestor_ids(id: &str) -> Vec<String> {
    let mut result = vec![];
    let mut current = id.to_string();
    while let Some(pos) = current.rfind('.') {
        let parent = current[..pos].to_string();
        result.push(parent.clone());
        current = parent;
    }
    result
}

/// Heuristic: does this string look like a UUID?
/// UUIDs have the pattern 8-4-4-4-12 hex digits, e.g.
/// `550e8400-e29b-41d4-a716-446655440000`.
pub fn looks_like_uuid(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() != 36 {
        return false;
    }
    // Check dash positions.
    for &pos in &[8, 13, 18, 23] {
        if chars[pos] != '-' {
            return false;
        }
    }
    // All other chars must be hex digits.
    for (i, &c) in chars.iter().enumerate() {
        if i == 8 || i == 13 || i == 18 || i == 23 {
            continue;
        }
        if !c.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

/// Rewrite a ticket file if its `id` is a human-readable slug (not a UUID),
/// assigning a random UUID and preserving the old id value as the `slug` field.
/// Returns `true` if the file was modified.
///
/// This handles tickets created manually (e.g. by agents without ticketry CLI)
/// so that `depends_on` references can be normalized to UUIDs.
pub fn upgrade_slug_id_to_uuid(path: &Path) -> Result<bool> {
    let content = std::fs::read_to_string(path)?;
    let (mut fm, description) = parser::split_frontmatter(&content)?;

    if looks_like_uuid(&fm.id) {
        return Ok(false);
    }

    let old_id = fm.id.clone();
    fm.id = Uuid::new_v4().to_string();
    fm.slug = old_id;

    let yaml = serde_yaml::to_string(&fm)?;
    let new_content = if description.is_empty() {
        format!("---\n{yaml}---\n")
    } else {
        format!("---\n{yaml}---\n\n{description}")
    };
    std::fs::write(path, new_content)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ticket::Ticket;
    use std::collections::BTreeMap;
    use tempfile::TempDir;

    fn open_temp_db(dir: &TempDir) -> Database {
        let db_path = dir.path().join(".ticketry").join("index.db");
        Database::open(&db_path).unwrap()
    }

    fn mk_ticket(id: &str, branch: &str) -> Ticket {
        Ticket {
            id: id.to_string(),
            slug: id.to_string(),
            status: "todo".to_string(),
            parent_id: None,
            is_milestone: false,
            title: "T".to_string(),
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
            ticket_type: None,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            extra: HashMap::new(),
            path: std::path::PathBuf::from(format!("/tmp/{id}.task.md")),
            branch: branch.to_string(),
            description: String::new(),
        }
    }

    #[test]
    fn ticket_relations_table_created_and_migration_idempotent() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join(".ticketry").join("index.db");
        {
            let db = Database::open(&db_path).unwrap();
            let n: i64 = db
                .conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='ticket_relations'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "ticket_relations table must exist after open");
        }
        // Re-opening (re-running init_schema) must not error — idempotent.
        let db = Database::open(&db_path).unwrap();
        let n: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='ticket_relations'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
        // Existing milestones table must still be present (preserved).
        let m: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='ticket_milestones'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(m, 1);
    }

    #[test]
    fn upsert_populates_relations_and_get_queries_are_correct() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        // Contained ticket "task-child" lists two containers under `contains`.
        let mut child = mk_ticket("task-child", branch);
        child.relations.insert(
            "contains".to_string(),
            vec!["c1".to_string(), "c2".to_string()],
        );
        child
            .relations
            .insert("blocks".to_string(), vec!["b1".to_string()]);
        db.upsert_ticket(&child).unwrap();

        // get_relation_sources: containers of the contained ticket.
        let sources = db
            .get_relation_sources("task-child", "contains", branch)
            .unwrap();
        assert_eq!(sources, vec!["c1".to_string(), "c2".to_string()]);
        let blocks = db
            .get_relation_sources("task-child", "blocks", branch)
            .unwrap();
        assert_eq!(blocks, vec!["b1".to_string()]);

        // get_relations: targets a source contains.
        let c1_targets = db.get_relations("c1", "contains", branch).unwrap();
        assert_eq!(c1_targets, vec!["task-child".to_string()]);
        let c2_targets = db.get_relations("c2", "contains", branch).unwrap();
        assert_eq!(c2_targets, vec!["task-child".to_string()]);

        // Branch isolation.
        assert!(db
            .get_relation_sources("task-child", "contains", "other")
            .unwrap()
            .is_empty());

        // Round-trip through query_tickets: relations map is repopulated.
        let fetched = db.get_ticket("task-child", branch).unwrap();
        assert_eq!(
            fetched.relations.get("contains"),
            Some(&vec!["c1".to_string(), "c2".to_string()])
        );
        assert_eq!(
            fetched.relations.get("blocks"),
            Some(&vec!["b1".to_string()])
        );
    }

    #[test]
    fn re_upsert_replaces_relations_for_target() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        let mut child = mk_ticket("task-child", branch);
        child.relations.insert(
            "contains".to_string(),
            vec!["c1".to_string(), "c2".to_string()],
        );
        db.upsert_ticket(&child).unwrap();

        // Remove c1; only c2 should remain.
        child
            .relations
            .insert("contains".to_string(), vec!["c2".to_string()]);
        db.upsert_ticket(&child).unwrap();

        let sources = db
            .get_relation_sources("task-child", "contains", branch)
            .unwrap();
        assert_eq!(sources, vec!["c2".to_string()]);
    }

    #[test]
    fn delete_ticket_clears_relation_edges_on_both_endpoints() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        let mut child = mk_ticket("task-child", branch);
        child
            .relations
            .insert("contains".to_string(), vec!["c1".to_string()]);
        db.upsert_ticket(&child).unwrap();

        db.delete_ticket("task-child", branch).unwrap();
        assert!(db
            .get_relation_sources("task-child", "contains", branch)
            .unwrap()
            .is_empty());
        assert!(db
            .get_relations("c1", "contains", branch)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn relations_contains_populates_ticket_milestones_when_milestones_empty() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        let mut t = mk_ticket("task-2", branch);
        t.relations
            .insert("contains".to_string(), vec!["ms-2".to_string()]);
        db.upsert_ticket(&t).unwrap();

        let fetched = db.get_ticket("task-2", branch).unwrap();
        assert_eq!(fetched.milestones, vec!["ms-2".to_string()]);

        let filter = TicketFilter {
            branch: Some(branch.to_string()),
            milestone_id: Some("ms-2".to_string()),
            is_milestone: Some(false),
            ..Default::default()
        };
        let members = db.query_tickets(&filter).unwrap();
        assert_eq!(members.len(), 1);
        assert_eq!(members[0].id, "task-2");
    }

    #[test]
    fn milestones_behavior_unchanged_alongside_relations() {
        // The legacy `milestones` field must still populate ticket_milestones
        // and survive query round-trips, independent of the relations map.
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        let mut t = mk_ticket("task-1", branch);
        t.milestones = vec!["ms-1".to_string()];
        // Relations map empty: must not interfere with milestones.
        db.upsert_ticket(&t).unwrap();

        let fetched = db.get_ticket("task-1", branch).unwrap();
        assert_eq!(fetched.milestones, vec!["ms-1".to_string()]);
        assert!(fetched.relations.is_empty());

        // ticket_milestones row must exist.
        let n: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM ticket_milestones WHERE ticket_id=?1 AND milestone_id=?2 AND branch=?3",
                params!["task-1", "ms-1", branch],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn query_unblocked_and_blocked_match_query_tickets_column_layout() {
        // Regression: both dependency queries must SELECT t.ticket_type so
        // query_tickets_raw column indices align with query_tickets.
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        let mut t = mk_ticket("task-next", branch);
        t.ticket_type = Some("task".to_string());
        db.upsert_ticket(&t).unwrap();

        let cfg: crate::Config = toml::from_str(
            r#"[statuses]
list = ["todo", "done", "archived"]
default = "todo"
"#,
        )
        .unwrap();

        let unblocked = db.query_unblocked(None, &[], None, &cfg).unwrap();
        assert_eq!(unblocked.len(), 1);
        assert_eq!(unblocked[0].ticket_type.as_deref(), Some("task"));

        let blocked = db.query_blocked(None, &[], None, &cfg).unwrap();
        assert!(blocked.is_empty());
    }
}
