use crate::error::Result;
use crate::parser;

use super::{Database, TicketFilter};

/// Auto-derive parent and milestone states after a child ticket is set to "done".
/// Returns (auto_closed_parent_ids, auto_closed_milestone_ids).
/// Does nothing if the ticket is not in "done" status.
/// The `config` is used to determine which statuses count as "terminal" for
/// sibling checks (generalises the old "done || archived" hardcode).
impl Database {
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
    /// and walk upward. Returns the IDs of all parents that should be auto-closed.
    ///
    /// `parent_id` is user-editable frontmatter, so two tickets can name each other as
    /// parents. A `visited` set guards the upward walk against that cycle, mirroring
    /// how `get_descendant_ids` guards the downward direction — without it, a parent
    /// cycle recurses forever and overflows the stack the next time a related ticket
    /// is set `done`.
    fn collect_parents_to_auto_close(
        &self,
        branch: &str,
        ticket_id: &str,
        config: &crate::Config,
    ) -> Result<Vec<String>> {
        let mut closed = Vec::new();
        let mut visited = std::collections::HashSet::new();
        let mut current_id = ticket_id.to_string();

        loop {
            let ticket = match self.get_ticket(&current_id, branch) {
                Ok(t) => t,
                Err(_) => break,
            };

            let parent_id = match &ticket.parent_id {
                Some(pid) => pid.clone(),
                None => break,
            };

            // Cycle guard: if we've already walked through this parent on this
            // upward walk, stop instead of looping forever.
            if !visited.insert(parent_id.clone()) {
                break;
            }

            // Get the parent ticket.
            let parent = match self.get_ticket(&parent_id, branch) {
                Ok(p) => p,
                Err(_) => break,
            };

            // If parent is already terminal (closed), skip (but still walk upward).
            if config.is_terminal_status(&parent.status) {
                current_id = parent_id;
                continue;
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
                current_id = parent_id;
            } else {
                break;
            }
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ticket::Ticket;
    use std::collections::{BTreeMap, HashMap};
    use tempfile::TempDir;

    fn open_temp_db(dir: &TempDir) -> Database {
        let db_path = dir.path().join(".ticketry").join("index.db");
        Database::open(&db_path).unwrap()
    }

    fn mk_ticket(id: &str, status: &str, parent_id: Option<&str>, branch: &str) -> Ticket {
        Ticket {
            id: id.to_string(),
            slug: id.to_string(),
            status: status.to_string(),
            parent_id: parent_id.map(|p| p.to_string()),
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

    fn test_config() -> crate::Config {
        toml::from_str(
            r#"[statuses]
list = ["todo", "done"]
default = "todo"
terminal = ["done"]
"#,
        )
        .expect("test config parses")
    }

    /// task-178: `parent_id` is user-editable frontmatter, so two tickets can name
    /// each other as parents. Before the fix, `collect_parents_to_auto_close` would
    /// recurse upward forever on a cycle like this and overflow the stack. This test
    /// merely running to completion (rather than crashing the test process) is the
    /// regression check; the assertion on `closed` additionally pins down that the
    /// walk still produces a sensible result once the cycle guard kicks in.
    #[test]
    fn parent_cycle_terminates_instead_of_stack_overflowing() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";
        let config = test_config();

        // task-a is done and names task-b as its parent.
        // task-b is not yet terminal and names task-a as *its* parent — a direct
        // two-node parent_id cycle. task-a is also task-b's only child.
        let a = mk_ticket("task-a", "done", Some("task-b"), branch);
        let b = mk_ticket("task-b", "todo", Some("task-a"), branch);
        db.upsert_ticket(&a).unwrap();
        db.upsert_ticket(&b).unwrap();

        // Must return promptly instead of overflowing the stack.
        let closed = db.parents_to_auto_close(branch, "task-a", &config).unwrap();

        // task-b's only child (task-a) is done, so task-b auto-closes. The cycle
        // guard then stops the upward walk instead of recursing forever between
        // task-a and task-b.
        assert_eq!(closed, vec!["task-b".to_string()]);
    }

    /// Same cycle, but both tickets already terminal so every step takes the
    /// "parent already closed, keep walking" branch — the branch most directly
    /// implicated in the original unbounded-recursion bug.
    #[test]
    fn parent_cycle_of_terminal_tickets_terminates_with_empty_result() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";
        let config = test_config();

        let a = mk_ticket("task-a", "done", Some("task-b"), branch);
        let b = mk_ticket("task-b", "done", Some("task-a"), branch);
        db.upsert_ticket(&a).unwrap();
        db.upsert_ticket(&b).unwrap();

        let closed = db.parents_to_auto_close(branch, "task-a", &config).unwrap();

        // Both are already terminal, so there is nothing left to auto-close —
        // the important thing is that this line is ever reached at all.
        assert!(closed.is_empty());
    }
}
