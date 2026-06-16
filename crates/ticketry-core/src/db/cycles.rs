use std::collections::{HashMap, HashSet};

use rusqlite::params;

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
