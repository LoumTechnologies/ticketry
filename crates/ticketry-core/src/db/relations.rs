use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::params;
use tracing::debug;

use crate::error::Result;
use crate::parser;
use crate::ticket::Ticket;

use super::cycles::find_cycle_path;
use super::{looks_like_uuid, Database};

/// Return the target IDs related to `ticket_id` as a source under
/// `relation_name` on `branch`. For the `contains` relation this answers
/// "what does this container hold?". Results are sorted for determinism.
impl Database {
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
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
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
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Populate the `relations` map (relation name → source/container IDs) on
    /// each ticket from `ticket_relations`. The map mirrors the frontmatter
    /// representation: it lives on the contained ticket (the target).
    pub(crate) fn load_relations_into(&self, tickets: &mut [Ticket]) -> Result<()> {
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
    pub(crate) fn load_all_deps(&self, branch: &str) -> Result<HashMap<String, Vec<String>>> {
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

    /// Returns the cycle path if replacing `from_id`'s dependency set with
    /// `deps` would introduce a cycle.
    pub fn check_would_have_cycle(
        &self,
        branch: &str,
        from_id: &str,
        deps: &[String],
    ) -> Result<Option<Vec<String>>> {
        let mut all_deps = self.load_all_deps(branch)?;
        all_deps.insert(from_id.to_string(), deps.to_vec());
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
        // task-122: demoted from INFO to DEBUG so the dependency's slug does not
        // leak onto the default stderr channel (a `2>&1` capture during scripted
        // `new --json` runs previously matched this line's slug).
        debug!(
            "slug-or-uuid mismatch in depends_on for {}: {:?} → {:?}",
            path.display(),
            fm.depends_on,
            resolved
        );
        fm.depends_on = resolved;
        parser::canonicalize_frontmatter_for_write(&mut fm);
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
            .next()
            .transpose()?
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
}
