use std::collections::{HashMap, HashSet};

use crate::error::Result;

use super::Database;

impl Database {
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
        // Every hierarchical descendant of a directly-cyclic ticket is also
        // "affected". Ticket ids are UUIDs (since milestone-10), so ancestry
        // can't be derived by parsing dots out of the id; walk `parent_id`
        // via `get_descendant_ids`, which already does this correctly (and
        // is used elsewhere, e.g. rollup auto-close).
        let mut affected = direct.clone();
        for id in &direct {
            affected.extend(self.get_descendant_ids(id, branch)?);
        }
        Ok(affected)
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
pub(crate) fn find_cycle_path(
    deps: &HashMap<String, Vec<String>>,
    from_id: &str,
) -> Option<Vec<String>> {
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

    fn mk_ticket(id: &str, parent_id: Option<&str>, branch: &str) -> Ticket {
        Ticket {
            id: id.to_string(),
            slug: id.to_string(),
            status: "todo".to_string(),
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
            extra: BTreeMap::new(),
            path: std::path::PathBuf::from(format!("/tmp/{id}.task.md")),
            branch: branch.to_string(),
            description: String::new(),
        }
    }

    /// Regression test for the bug where descendant expansion relied on
    /// parsing dots out of the ticket **id** (a dead convention since ids
    /// became UUIDs). A child ticket (linked via `parent_id`, not by any
    /// dot-in-id convention) of a directly-cyclic ticket must be flagged as
    /// affected.
    #[test]
    fn descendant_of_cyclic_ticket_is_flagged_via_parent_id() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        // Two UUID-style ids in a direct cycle: a <-> b.
        let id_a = "11111111-1111-1111-1111-111111111111";
        let id_b = "22222222-2222-2222-2222-222222222222";
        let id_child = "33333333-3333-3333-3333-333333333333";
        let id_unrelated = "44444444-4444-4444-4444-444444444444";

        let mut a = mk_ticket(id_a, None, branch);
        a.depends_on = vec![id_b.to_string()];
        let mut b = mk_ticket(id_b, None, branch);
        b.depends_on = vec![id_a.to_string()];
        // Child of `a` via parent_id — note the id has no dot-based
        // relationship to `a`'s id, so the old rfind('.') logic could
        // never have linked them.
        let child = mk_ticket(id_child, Some(id_a), branch);
        let unrelated = mk_ticket(id_unrelated, None, branch);

        db.upsert_ticket(&a).unwrap();
        db.upsert_ticket(&b).unwrap();
        db.upsert_ticket(&child).unwrap();
        db.upsert_ticket(&unrelated).unwrap();

        let affected = db.find_cycle_ids_and_affected(branch).unwrap();

        assert!(affected.contains(id_a), "directly cyclic ticket a");
        assert!(affected.contains(id_b), "directly cyclic ticket b");
        assert!(
            affected.contains(id_child),
            "child of a cyclic ticket must be flagged as affected via parent_id"
        );
        assert!(
            !affected.contains(id_unrelated),
            "unrelated ticket must not be flagged"
        );
    }
}
