use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::db::Database;
use crate::error::{Error, Result};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Config {
    pub statuses: StatusConfig,
    #[serde(default)]
    pub ticket: TicketConfig,
    #[serde(default)]
    pub workflow: WorkflowConfig,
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

// ============================================================================
// Workflow rules (task-79)
//
// Declarative transition guards for `[[workflow.rules]]` in `.ticketry.toml`.
// The full vocabulary is documented in `docs/workflow-rules.md`.
//
// NOTE FOR PARALLEL WORK (task-84): `WorkflowConfig` deliberately carries only
// `rules` and is `#[serde(default)]` so a later-added `automations` field does
// not break existing configs. Append new fields to `WorkflowConfig` rather than
// touching the root `Config` struct.
// ============================================================================

/// The `[workflow]` table. Holds declarative workflow rules (and, in future,
/// automations — see task-84).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct WorkflowConfig {
    /// Transition guards: `[[workflow.rules]]` entries.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<WorkflowRule>,
}

/// A single declarative transition guard.
///
/// A rule blocks a status (or field) change when its condition is not met.
/// Exactly one of `require`, `require_all`, or `forbid_if` must be set; this is
/// validated at load time by [`Config::validate`].
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowRule {
    /// Machine-readable identifier, surfaced in health-check output.
    pub code: String,

    /// The target status this rule guards. The rule only fires when a ticket
    /// transitions *into* this status.
    pub on_transition_to: String,

    /// Block the transition unless this single condition holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require: Option<Condition>,

    /// Block the transition unless *all* of these conditions hold (AND).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_all: Option<Vec<Condition>>,

    /// Block the transition if this condition holds (negative guard).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forbid_if: Option<Condition>,

    /// User-facing message shown when the rule blocks a transition.
    pub message: String,

    /// Severity of a violation. Defaults to [`Severity::Error`].
    #[serde(default)]
    pub severity: Severity,
}

impl WorkflowRule {
    /// Count how many of the mutually-exclusive condition slots are set.
    fn condition_slots(&self) -> usize {
        self.require.is_some() as usize
            + self.require_all.is_some() as usize
            + self.forbid_if.is_some() as usize
    }
}

/// Severity of a workflow-rule violation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Block the transition (default).
    #[default]
    Error,
    /// Allow the transition but surface a warning.
    Warn,
}

/// A single condition over a ticket field. Shared vocabulary used by both
/// workflow rules (task-79) and automations (task-84).
///
/// Exactly one matcher key is set per condition (`present`, `eq`, `one_of`, or
/// `becomes`). `becomes` is reserved for automation triggers and is accepted
/// here so the vocabulary stays unified.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    /// The ticket field this condition inspects.
    pub field: String,

    /// Field must be present (non-null / non-empty).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub present: Option<bool>,

    /// Field must equal this value exactly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eq: Option<toml::Value>,

    /// Field value must be one of these values (set membership).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub one_of: Option<Vec<toml::Value>>,

    /// Automation trigger: the field changed *to* this value. Reserved for
    /// task-84; ignored by workflow-rule evaluation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub becomes: Option<toml::Value>,
}

// ============================================================================
// End workflow rules (task-79)
// ============================================================================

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
    fn validate(&self) -> Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Parse a full config from a TOML string and run load-time validation,
    /// mirroring what `Config::load` does after reading the file.
    fn parse(toml_src: &str) -> Result<Config> {
        let config: Config = toml::from_str(toml_src)?;
        config.validate()?;
        Ok(config)
    }

    const BASE: &str = r#"
[statuses]
list = ["todo", "in-progress", "done", "cancelled"]
default = "todo"
"#;

    #[test]
    fn parses_all_three_rule_shapes() {
        let toml_src = format!(
            "{BASE}{}",
            r#"
# 1. Transition guard
[[workflow.rules]]
code = "reviewer-required"
on_transition_to = "in-progress"
message = "Pick a reviewer from the allowlist first."
require = { field = "reviewer", one_of = ["alice", "bob"] }

# 2. Field precondition (AND)
[[workflow.rules]]
code = "tested-before-merge"
on_transition_to = "done"
message = "Mark the ticket tested and reviewed before merging."
require_all = [
    { field = "tested", eq = true },
    { field = "reviewer", present = true },
]

# 3. Permanent state guard
[[workflow.rules]]
code = "no-cancel-after-merge"
on_transition_to = "cancelled"
severity = "error"
message = "Merged work cannot be cancelled."
forbid_if = { field = "merged_at", present = true }
"#
        );

        let config = parse(&toml_src).expect("valid config should parse");
        let rules = &config.workflow.rules;
        assert_eq!(rules.len(), 3);

        assert_eq!(rules[0].code, "reviewer-required");
        assert!(rules[0].require.is_some());
        assert_eq!(rules[0].severity, Severity::Error);

        assert_eq!(rules[1].require_all.as_ref().unwrap().len(), 2);

        assert!(rules[2].forbid_if.is_some());
        assert_eq!(rules[2].severity, Severity::Error);
    }

    #[test]
    fn rejects_multiple_condition_slots() {
        let toml_src = format!(
            "{BASE}{}",
            r#"
[[workflow.rules]]
code = "conflicting"
on_transition_to = "done"
message = "boom"
require = { field = "tested", eq = true }
forbid_if = { field = "merged_at", present = true }
"#
        );

        let err = parse(&toml_src).expect_err("conflicting condition slots must error");
        assert!(matches!(err, Error::Config(_)), "got: {err:?}");
    }

    #[test]
    fn rejects_missing_condition_slot() {
        let toml_src = format!(
            "{BASE}{}",
            r#"
[[workflow.rules]]
code = "empty"
on_transition_to = "done"
message = "no condition set"
"#
        );

        let err = parse(&toml_src).expect_err("rule with no condition must error");
        assert!(matches!(err, Error::Config(_)), "got: {err:?}");
    }

    #[test]
    fn rejects_unknown_field_in_rule() {
        let toml_src = format!(
            "{BASE}{}",
            r#"
[[workflow.rules]]
code = "typo"
on_transition_to = "done"
message = "has a typo'd key"
require = { field = "tested", eq = true }
requrie_all = []
"#
        );

        let err = parse(&toml_src).expect_err("unknown field must error");
        assert!(matches!(err, Error::Toml(_)), "got: {err:?}");
    }

    #[test]
    fn workflow_table_is_optional() {
        let config = parse(BASE).expect("config without [workflow] should parse");
        assert!(config.workflow.rules.is_empty());
    }
}
