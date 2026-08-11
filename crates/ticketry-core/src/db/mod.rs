use rusqlite::{params, Connection};
use std::path::Path;

use crate::error::Result;
use crate::ticket::{AcItem, Ticket};

mod cycles;
mod filter;
mod query;
mod reindex;
mod relations;
mod rollup;
mod schema;

pub use filter::{FieldFilter, FilterOp, SlugDisplay, SortSpec, TicketFilter};
pub use reindex::{looks_like_uuid, upgrade_slug_id_to_uuid};

pub struct Database {
    pub(crate) conn: Connection,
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

    /// Insert or replace `ticket` and all of its related rows (labels,
    /// milestones, relations, dependencies, acceptance criteria, notes,
    /// references) across their respective tables.
    ///
    /// The whole operation runs inside its own SQLite SAVEPOINT so that
    /// direct callers (status/edit/field writes, MCP `set_status`,
    /// automations, web handlers) get atomicity too: without it, an
    /// interruption or mid-sequence error (e.g. lock contention) between the
    /// ~8 statements could leave partial state, such as the ticket row
    /// replaced but old labels/deps deleted and never reinserted. Savepoints
    /// nest, so this is also safe when called from within `reindex_branch`'s
    /// own `SAVEPOINT reindex` — use a distinct name here to avoid colliding
    /// with it.
    pub fn upsert_ticket(&self, ticket: &Ticket) -> Result<()> {
        self.conn.execute_batch("SAVEPOINT upsert_ticket")?;
        let result = self.do_upsert_ticket(ticket);
        match &result {
            Ok(()) => {
                self.conn.execute_batch("RELEASE SAVEPOINT upsert_ticket")?;
            }
            Err(_) => {
                let _ = self
                    .conn
                    .execute_batch("ROLLBACK TO SAVEPOINT upsert_ticket");
                let _ = self.conn.execute_batch("RELEASE SAVEPOINT upsert_ticket");
            }
        }
        result
    }

    fn do_upsert_ticket(&self, ticket: &Ticket) -> Result<()> {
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
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut stmt = self.conn.prepare(
            "SELECT text FROM ticket_notes WHERE ticket_id=?1 AND branch=?2 ORDER BY position",
        )?;
        ticket.notes = stmt
            .query_map(params![ticket.id, ticket.branch], |row| {
                row.get::<_, String>(0)
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut stmt = self.conn.prepare(
            "SELECT ref_text FROM ticket_refs WHERE ticket_id=?1 AND branch=?2 ORDER BY position",
        )?;
        ticket.references = stmt
            .query_map(params![ticket.id, ticket.branch], |row| {
                row.get::<_, String>(0)
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok(())
    }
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
            extra: BTreeMap::new(),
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

    #[test]
    fn query_tickets_filters_by_status_and_branch() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        let mut done = mk_ticket("task-done", branch);
        done.status = "done".to_string();
        db.upsert_ticket(&done).unwrap();

        let mut todo = mk_ticket("task-todo", branch);
        todo.status = "todo".to_string();
        db.upsert_ticket(&todo).unwrap();

        let mut other = mk_ticket("task-other", "feature");
        other.status = "todo".to_string();
        db.upsert_ticket(&other).unwrap();

        let filter = TicketFilter {
            branch: Some(branch.to_string()),
            status: Some("done".to_string()),
            ..Default::default()
        };
        let results = db.query_tickets(&filter).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "task-done");

        let all_main = db
            .query_tickets(&TicketFilter {
                branch: Some(branch.to_string()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(all_main.len(), 2);
    }

    #[test]
    fn upsert_ticket_commits_all_related_rows_on_success() {
        // A successful upsert must commit the ticket row and every related
        // table (labels, ac, notes, refs, deps) together — proving the new
        // SAVEPOINT wrapper still releases (rather than accidentally rolling
        // back or leaving an open transaction) on the happy path.
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        let mut t = mk_ticket("task-atomic", branch);
        t.labels = vec!["a".to_string(), "b".to_string()];
        t.depends_on = vec!["task-dep".to_string()];
        t.acceptance_criteria = vec![crate::ticket::AcItem {
            text: "criterion".to_string(),
            done: false,
        }];
        t.notes = vec!["note-1".to_string()];
        t.references = vec!["ref-1".to_string()];
        db.upsert_ticket(&t).unwrap();

        let fetched = db.get_ticket("task-atomic", branch).unwrap();
        assert_eq!(fetched.labels, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(fetched.depends_on, vec!["task-dep".to_string()]);
        assert_eq!(fetched.acceptance_criteria.len(), 1);
        assert_eq!(fetched.notes, vec!["note-1".to_string()]);
        assert_eq!(fetched.references, vec!["ref-1".to_string()]);

        // The connection must not be left inside an open (unreleased)
        // savepoint/transaction after a successful upsert.
        assert!(db.conn.is_autocommit());
    }

    #[test]
    fn labels_containing_commas_round_trip_as_a_single_label() {
        // Regression (task-180): query_tickets/query_tickets_raw used to fold
        // labels with GROUP_CONCAT's default comma separator and re-split on
        // ',', so a label like "needs review, urgent" came back as two
        // labels. GROUP_CONCAT now uses char(31) and the Rust side splits on
        // '\u{1f}' instead, so a comma inside a label must survive intact.
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        let mut t = mk_ticket("task-comma-label", branch);
        t.labels = vec!["needs review, urgent".to_string(), "backend".to_string()];
        db.upsert_ticket(&t).unwrap();

        // get_ticket -> query_tickets path.
        let fetched = db.get_ticket("task-comma-label", branch).unwrap();
        assert_eq!(fetched.labels.len(), 2);
        assert!(fetched.labels.contains(&"needs review, urgent".to_string()));
        assert!(fetched.labels.contains(&"backend".to_string()));

        // query_unblocked/query_blocked -> query_tickets_raw path.
        let cfg: crate::Config = toml::from_str(
            r#"[statuses]
list = ["todo", "done", "archived"]
default = "todo"
"#,
        )
        .unwrap();
        let unblocked = db.query_unblocked(None, &[], None, &cfg).unwrap();
        assert_eq!(unblocked.len(), 1);
        assert_eq!(unblocked[0].labels.len(), 2);
        assert!(unblocked[0]
            .labels
            .contains(&"needs review, urgent".to_string()));
    }

    #[test]
    fn upsert_ticket_rolls_back_all_tables_on_mid_sequence_failure() {
        // Simulate the "database is locked" / interrupted-write scenario the
        // ticket describes: force a failure partway through upsert_ticket's
        // statement sequence (after tickets/labels/milestones/relations/deps
        // have already run, while inserting ticket_ac) via a trigger, and
        // verify the SAVEPOINT rolls back *everything* — including the
        // ticket row and labels that were written earlier in the same call —
        // rather than leaving partial state.
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        let mut original = mk_ticket("task-atomic", branch);
        original.title = "old title".to_string();
        original.labels = vec!["keep".to_string()];
        db.upsert_ticket(&original).unwrap();

        // Inject a failure on the ticket_ac insert, which happens after the
        // ticket row, labels, milestones, relations, and deps have already
        // been written within the same upsert_ticket call.
        db.conn
            .execute_batch(
                "CREATE TRIGGER fail_ac_insert BEFORE INSERT ON ticket_ac
                 BEGIN
                     SELECT RAISE(ABORT, 'injected failure for test');
                 END;",
            )
            .unwrap();

        let mut modified = mk_ticket("task-atomic", branch);
        modified.title = "new title".to_string();
        modified.labels = vec!["changed".to_string()];
        modified.acceptance_criteria = vec![crate::ticket::AcItem {
            text: "criterion".to_string(),
            done: false,
        }];
        let result = db.upsert_ticket(&modified);
        assert!(result.is_err());

        // Drop the trigger so subsequent reads/writes in this test proceed
        // normally.
        db.conn
            .execute_batch("DROP TRIGGER fail_ac_insert")
            .unwrap();

        // The entire failed upsert must have rolled back: the ticket row and
        // labels must still reflect the original state, not a partial mix.
        let fetched = db.get_ticket("task-atomic", branch).unwrap();
        assert_eq!(fetched.title, "old title");
        assert_eq!(fetched.labels, vec!["keep".to_string()]);

        // The connection must not be left inside an open (unreleased)
        // savepoint/transaction after a rolled-back upsert.
        assert!(db.conn.is_autocommit());
    }

    #[test]
    fn unparseable_timestamp_falls_back_to_epoch_not_now() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        db.upsert_ticket(&mk_ticket("task-corrupt", branch))
            .unwrap();

        // Corrupt the stored updated_at so RFC-3339 parsing fails.
        db.conn
            .execute(
                "UPDATE tickets SET updated_at='not-a-timestamp' WHERE id='task-corrupt'",
                [],
            )
            .unwrap();

        let fetched = db.get_ticket("task-corrupt", branch).unwrap();
        // Must fall back to the Unix epoch, NOT Utc::now() (which would make the
        // corrupt row masquerade as freshly updated).
        assert_eq!(
            fetched.updated_at,
            chrono::DateTime::from_timestamp(0, 0).unwrap(),
            "unparseable updated_at must fall back to the Unix epoch"
        );
    }

    #[test]
    fn corrupt_row_error_propagates_instead_of_being_dropped() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        db.upsert_ticket(&mk_ticket("task-a", branch)).unwrap();
        // Store a BLOB slug so decoding the `String` column fails at query time
        // (a BLOB is not coerced by TEXT affinity, unlike an integer). This must
        // surface as an error rather than silently dropping the row.
        db.conn
            .execute("UPDATE tickets SET slug=X'00ff' WHERE id='task-a'", [])
            .unwrap();

        assert!(
            db.get_slugs_matching(branch, "%").is_err(),
            "a row that fails to decode must propagate an error, not be dropped"
        );
    }
}
