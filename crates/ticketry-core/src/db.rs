use chrono::DateTime;
use rusqlite::{params, types::Value, Connection};
use std::path::Path;

use crate::{
    error::Result,
    ticket::{Priority, Ticket},
};

pub struct Database {
    conn: Connection,
}

#[derive(Debug, Default)]
pub struct TicketFilter {
    pub branch: Option<String>,
    pub all_branches: bool,
    pub status: Option<String>,
    pub assignee: Option<String>,
    pub milestone_id: Option<String>,
    pub label: Option<String>,
    pub parent_id: Option<String>,
    pub is_milestone: Option<bool>,
}

impl Database {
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
                id          TEXT NOT NULL,
                branch      TEXT NOT NULL,
                status      TEXT NOT NULL,
                parent_id   TEXT,
                is_milestone INTEGER NOT NULL DEFAULT 0,
                title       TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                assignee    TEXT,
                priority    TEXT,
                created_at  TEXT NOT NULL,
                updated_at  TEXT NOT NULL,
                path        TEXT NOT NULL,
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
            CREATE INDEX IF NOT EXISTS idx_tickets_status   ON tickets(status);
            CREATE INDEX IF NOT EXISTS idx_tickets_branch   ON tickets(branch);
            CREATE INDEX IF NOT EXISTS idx_tickets_parent   ON tickets(parent_id);
            CREATE INDEX IF NOT EXISTS idx_labels_label     ON ticket_labels(label);
            CREATE INDEX IF NOT EXISTS idx_milestones_ms    ON ticket_milestones(milestone_id);
            ",
        )?;
        Ok(())
    }

    pub fn upsert_ticket(&self, ticket: &Ticket) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO tickets
             (id, branch, status, parent_id, is_milestone, title, description,
              assignee, priority, created_at, updated_at, path)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                ticket.id,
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
        for ms in &ticket.milestones {
            self.conn.execute(
                "INSERT INTO ticket_milestones (ticket_id, branch, milestone_id) VALUES (?1,?2,?3)",
                params![ticket.id, ticket.branch, ms],
            )?;
        }

        Ok(())
    }

    pub fn delete_ticket(&self, id: &str, branch: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM tickets WHERE id=?1 AND branch=?2", params![id, branch])?;
        self.conn.execute(
            "DELETE FROM ticket_labels WHERE ticket_id=?1 AND branch=?2",
            params![id, branch],
        )?;
        self.conn.execute(
            "DELETE FROM ticket_milestones WHERE ticket_id=?1 AND branch=?2",
            params![id, branch],
        )?;
        Ok(())
    }

    pub fn clear_branch(&self, branch: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM tickets WHERE branch=?1", params![branch])?;
        self.conn
            .execute("DELETE FROM ticket_labels WHERE branch=?1", params![branch])?;
        self.conn
            .execute("DELETE FROM ticket_milestones WHERE branch=?1", params![branch])?;
        Ok(())
    }

    pub fn get_ticket(&self, id: &str, branch: &str) -> Result<Ticket> {
        let filter = TicketFilter {
            branch: Some(branch.to_string()),
            ..Default::default()
        };
        let mut tickets = self.query_tickets(&filter)?;
        tickets.retain(|t| t.id == id);
        tickets
            .into_iter()
            .next()
            .ok_or_else(|| crate::error::Error::NotFound(format!("{id}@{branch}")))
    }

    pub fn query_tickets(&self, filter: &TicketFilter) -> Result<Vec<Ticket>> {
        let mut wheres: Vec<String> = vec![];
        let mut params: Vec<Value> = vec![];

        if !filter.all_branches {
            if let Some(ref b) = filter.branch {
                wheres.push(format!("t.branch = ?{}", params.len() + 1));
                params.push(Value::Text(b.clone()));
            }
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
            wheres.push(format!("t.is_milestone = ?{}", params.len() + 1));
            params.push(Value::Integer(is_ms as i64));
        }
        if let Some(ref ms) = filter.milestone_id {
            wheres.push(format!(
                "EXISTS (SELECT 1 FROM ticket_milestones tm WHERE tm.ticket_id=t.id AND tm.branch=t.branch AND tm.milestone_id=?{})",
                params.len() + 1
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

        let where_clause = if wheres.is_empty() {
            "1=1".to_string()
        } else {
            wheres.join(" AND ")
        };

        let sql = format!(
            "SELECT t.id, t.branch, t.status, t.parent_id, t.is_milestone,
                    t.title, t.description, t.assignee, t.priority,
                    t.created_at, t.updated_at, t.path,
                    GROUP_CONCAT(DISTINCT tl.label)       AS labels,
                    GROUP_CONCAT(DISTINCT tm.milestone_id) AS milestone_ids
             FROM tickets t
             LEFT JOIN ticket_labels tl     ON tl.ticket_id=t.id AND tl.branch=t.branch
             LEFT JOIN ticket_milestones tm ON tm.ticket_id=t.id AND tm.branch=t.branch
             WHERE {where_clause}
             GROUP BY t.id, t.branch
             ORDER BY t.id"
        );

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |row| {
            let priority_str: Option<String> = row.get(8)?;
            let priority = priority_str
                .and_then(|s| s.parse::<Priority>().ok());

            let created_str: String = row.get(9)?;
            let updated_str: String = row.get(10)?;
            let path_str: String = row.get(11)?;

            let labels_str: Option<String> = row.get(12)?;
            let ms_str: Option<String> = row.get(13)?;

            let created_at = DateTime::parse_from_rfc3339(&created_str)
                .map(|d| d.with_timezone(&chrono::Utc))
                .unwrap_or_else(|_| chrono::Utc::now());
            let updated_at = DateTime::parse_from_rfc3339(&updated_str)
                .map(|d| d.with_timezone(&chrono::Utc))
                .unwrap_or_else(|_| chrono::Utc::now());

            Ok(Ticket {
                id: row.get(0)?,
                branch: row.get(1)?,
                status: row.get(2)?,
                parent_id: row.get(3)?,
                is_milestone: row.get::<_, i32>(4)? != 0,
                title: row.get(5)?,
                description: row.get(6)?,
                assignee: row.get(7)?,
                priority,
                created_at,
                updated_at,
                path: std::path::PathBuf::from(path_str),
                labels: labels_str
                    .map(|s| s.split(',').map(str::to_string).collect())
                    .unwrap_or_default(),
                milestones: ms_str
                    .map(|s| s.split(',').map(str::to_string).collect())
                    .unwrap_or_default(),
            })
        })?;

        let mut tickets = vec![];
        for row in rows {
            tickets.push(row?);
        }
        Ok(tickets)
    }
}
