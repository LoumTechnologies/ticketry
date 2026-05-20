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

impl Default for TicketConfig {
    fn default() -> Self {
        Self {
            id_prefix: default_id_prefix(),
            milestone_prefix: default_milestone_prefix(),
            definition_of_done: vec![],
        }
    }
}

impl Config {
    pub fn load(work_dir: &Path) -> Result<Self> {
        let path = work_dir.join("config.toml");
        let content = std::fs::read_to_string(&path).map_err(|e| {
            Error::Config(format!("Cannot read {}: {}", path.display(), e))
        })?;
        Ok(toml::from_str(&content)?)
    }

    pub fn is_valid_status(&self, status: &str) -> bool {
        self.statuses.list.iter().any(|s| s == status)
    }
}
