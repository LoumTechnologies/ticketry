use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::db::Database;
use crate::error::{Error, Result};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Config {
    pub statuses: StatusConfig,
    #[serde(default)]
    pub ticket: TicketConfig,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct StatusConfig {
    pub list: Vec<String>,
    pub default: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TicketConfig {
    #[serde(default = "default_id_prefix")]
    pub id_prefix: String,
    #[serde(default = "default_milestone_prefix")]
    pub milestone_prefix: String,
    /// Where new tickets are written by default (relative to repo root).
    #[serde(default = "default_location")]
    pub default_location: String,
    /// Default acceptance-criteria items applied to every new ticket.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub definition_of_done: Vec<String>,
    /// Minimum body length in characters. When set, a warning is emitted on
    /// ticket creation if the body is shorter than this threshold.
    /// Default: None (no minimum — backward compatible).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_body: Option<usize>,
}

fn default_id_prefix() -> String {
    "task".to_string()
}
fn default_milestone_prefix() -> String {
    "milestone".to_string()
}
fn default_location() -> String {
    "work".to_string()
}

impl Default for TicketConfig {
    fn default() -> Self {
        Self {
            id_prefix: default_id_prefix(),
            milestone_prefix: default_milestone_prefix(),
            default_location: default_location(),
            definition_of_done: vec![],
            min_body: None,
        }
    }
}

impl Config {
    /// Load from `{repo_root}/.ticketry.toml`.
    pub fn load(repo_root: &Path) -> Result<Self> {
        let path = repo_root.join(".ticketry.toml");
        let content = std::fs::read_to_string(&path).map_err(|e| {
            Error::Config(format!("Cannot read {}: {}", path.display(), e))
        })?;
        Ok(toml::from_str(&content)?)
    }

    /// Write back to `{repo_root}/.ticketry.toml`.
    pub fn save(&self, repo_root: &Path) -> Result<()> {
        let path = repo_root.join(".ticketry.toml");
        let content = toml::to_string_pretty(self)
            .map_err(|e| Error::Config(format!("Cannot serialise config: {e}")))?;
        std::fs::write(&path, content)
            .map_err(|e| Error::Config(format!("Cannot write {}: {}", path.display(), e)))?;
        Ok(())
    }

    /// Derive the next slug number by scanning existing tickets in the DB for
    /// the highest number with the given prefix on the given branch.
    /// E.g. when highest slug is "task-77", returns "task-78".
    /// Defaults to "{prefix}-1" if no tickets exist.
    pub fn next_slug(&self, db: &Database, branch: &str, is_milestone: bool) -> Result<String> {
        let prefix = if is_milestone {
            &self.ticket.milestone_prefix
        } else {
            &self.ticket.id_prefix
        };
        let pattern = format!("{prefix}-%");
        // Query for slugs matching "{prefix}-N" where N is a number.
        let slugs = db.get_slugs_matching(branch, &pattern)?;
        let max = slugs
            .iter()
            .filter_map(|s| {
                let suffix = s.strip_prefix(&format!("{prefix}-"))?;
                // Only count top-level slugs, not children (no dots)
                if suffix.contains('.') {
                    return None;
                }
                suffix.parse::<u64>().ok()
            })
            .max()
            .unwrap_or(0);
        Ok(format!("{prefix}-{}", max + 1))
    }

    pub fn is_valid_status(&self, status: &str) -> bool {
        self.statuses.list.iter().any(|s| s == status)
    }

    pub fn default_ticket_dir(&self, repo_root: &Path) -> std::path::PathBuf {
        repo_root.join(&self.ticket.default_location)
    }
}
