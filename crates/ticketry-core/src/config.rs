use serde::{Deserialize, Serialize};
use std::path::Path;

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
    /// Monotonically increasing counter for top-level task IDs.
    #[serde(default)]
    pub id_counter: u64,
    /// Monotonically increasing counter for milestone IDs.
    #[serde(default)]
    pub milestone_counter: u64,
    /// Default acceptance-criteria items applied to every new ticket.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub definition_of_done: Vec<String>,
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
            id_counter: 0,
            milestone_counter: 0,
            definition_of_done: vec![],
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

    /// Increment the task counter and return the new ID (e.g. `"task-5"`).
    pub fn next_task_id(&mut self) -> String {
        self.ticket.id_counter += 1;
        format!("{}-{}", self.ticket.id_prefix, self.ticket.id_counter)
    }

    /// Increment the milestone counter and return the new ID (e.g. `"milestone-3"`).
    pub fn next_milestone_id(&mut self) -> String {
        self.ticket.milestone_counter += 1;
        format!("{}-{}", self.ticket.milestone_prefix, self.ticket.milestone_counter)
    }

    pub fn is_valid_status(&self, status: &str) -> bool {
        self.statuses.list.iter().any(|s| s == status)
    }

    pub fn default_ticket_dir(&self, repo_root: &Path) -> std::path::PathBuf {
        repo_root.join(&self.ticket.default_location)
    }
}
