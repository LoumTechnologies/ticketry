use std::path::Path;

use regex::Regex;

use crate::error::Result;
use crate::Database;

use super::TicketIndex;

impl TicketIndex {
    /// Build a ticket index from the database for the given branch.
    pub fn from_db(db: &Database, repo_root: &Path, branch: &str) -> Result<Self> {
        let filter = crate::TicketFilter::default();
        let tickets = db.query_tickets(&filter)?;

        let mut index = Self::default();
        for t in &tickets {
            if t.branch != branch {
                continue;
            }
            if let Ok(rel) = t.path.strip_prefix(repo_root) {
                let rel_str = rel.to_string_lossy().to_string();
                if !t.slug.is_empty() {
                    index.slug_to_path.insert(t.slug.clone(), rel_str.clone());
                }
                index.id_to_path.insert(t.id.clone(), rel_str);
            }
        }
        Ok(index)
    }

    /// Look up the relative path for a ticket by slug or UUID.
    pub fn resolve_path(&self, reference: &str) -> Option<&str> {
        self.slug_to_path
            .get(reference)
            .or_else(|| self.id_to_path.get(reference))
            .map(String::as_str)
    }

    /// All known slugs (for regex building).
    pub fn known_slugs(&self) -> Vec<&str> {
        self.slug_to_path.keys().map(String::as_str).collect()
    }

    /// All known UUIDs.
    pub fn known_ids(&self) -> Vec<&str> {
        self.id_to_path.keys().map(String::as_str).collect()
    }
}

/// Builds a regex that matches any known ticket slug surrounded by word boundaries.
pub(crate) fn build_slug_pattern(slugs: &[&str]) -> Regex {
    let mut escaped: Vec<String> = slugs.iter().map(|s| regex::escape(s)).collect();
    escaped.sort_by_key(|b| std::cmp::Reverse(b.len())); // longest first
    Regex::new(&format!(r"\b({})\b", escaped.join("|"))).unwrap()
}

/// Builds a regex that matches any known ticket UUID.
pub(crate) fn build_uuid_pattern(ids: &[&str]) -> Regex {
    let mut escaped: Vec<String> = ids.iter().map(|s| regex::escape(s)).collect();
    escaped.sort_by_key(|b| std::cmp::Reverse(b.len()));
    Regex::new(&format!(r"\b({})\b", escaped.join("|"))).unwrap()
}
