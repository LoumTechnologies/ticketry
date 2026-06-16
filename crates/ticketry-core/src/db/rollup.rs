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
}
