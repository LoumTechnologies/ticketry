use crate::error::Result;

use super::Database;

impl Database {
    pub(crate) fn init_schema(&self) -> Result<()> {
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
}
