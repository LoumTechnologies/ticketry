use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::db::Database;
use crate::error::{Error, Result};

mod ticket;
mod ticket_types;
mod workflow;

#[cfg(test)]
mod tests;

pub use ticket::{StatusConfig, TicketConfig};
pub use ticket_types::{
    BodyRule, BodyRuleType, FieldConfig, FieldType, RelationConfig, RelationDirection,
    TicketTypeConfig,
};
pub use workflow::{
    Action, Automation, Condition, Severity, Target, Trigger, WorkflowConfig, WorkflowRule,
    DEFAULT_AUTOMATIONS_TOML,
};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Config {
    pub statuses: StatusConfig,
    #[serde(default)]
    pub ticket: TicketConfig,
    #[serde(default)]
    pub ticket_types: Vec<TicketTypeConfig>,
    #[serde(default)]
    pub workflow: WorkflowConfig,
}

impl Config {
    /// Load from `{repo_root}/.ticketry.toml`.
    pub fn load(repo_root: &Path) -> Result<Self> {
        let path = repo_root.join(".ticketry.toml");
        let content = std::fs::read_to_string(&path)
            .map_err(|e| Error::Config(format!("Cannot read {}: {}", path.display(), e)))?;
        let config: Config = toml::from_str(&content)?;
        config.validate()?;
        Ok(config)
    }

    /// Validate semantic constraints that serde cannot express on its own.
    ///
    /// Currently: each workflow rule must set exactly one of `require`,
    /// `require_all`, or `forbid_if`.
    pub(crate) fn validate(&self) -> Result<()> {
        for rule in &self.workflow.rules {
            match rule.condition_slots() {
                1 => {}
                0 => {
                    return Err(Error::Config(format!(
                        "workflow rule '{}' must set one of `require`, `require_all`, or `forbid_if`",
                        rule.code
                    )));
                }
                _ => {
                    return Err(Error::Config(format!(
                        "workflow rule '{}' sets more than one of `require`, `require_all`, `forbid_if` (they are mutually exclusive)",
                        rule.code
                    )));
                }
            }
        }
        Ok(())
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
    /// task-96: type_prefix overrides the default prefix for slug generation.
    pub fn next_slug(
        &self,
        db: &Database,
        branch: &str,
        is_milestone: bool,
        type_prefix: Option<&str>,
    ) -> Result<String> {
        let prefix = if let Some(tp) = type_prefix {
            tp.to_string()
        } else if is_milestone {
            self.ticket.milestone_prefix.clone()
        } else {
            self.ticket.id_prefix.clone()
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

    /// Statuses that count as terminal (finished). Customise via `[statuses] terminal = [...]`
    /// in .ticketry.toml. Legacy configs without the key default to ["done", "archived"].
    pub fn terminal_statuses(&self) -> Vec<String> {
        if !self.statuses.terminal.is_empty() {
            self.statuses.terminal.clone()
        } else {
            vec!["done".to_string(), "archived".to_string()]
        }
    }

    /// Returns true if `status` is one of the terminal (closed) statuses.
    pub fn is_terminal_status(&self, status: &str) -> bool {
        self.terminal_statuses().iter().any(|s| s == status)
    }

    pub fn default_ticket_dir(&self, repo_root: &Path) -> std::path::PathBuf {
        repo_root.join(&self.ticket.default_location)
    }
}
