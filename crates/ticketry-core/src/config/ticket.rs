use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct StatusConfig {
    pub list: Vec<String>,
    pub default: String,
    /// Statuses that represent completion/closure. Tickets in these statuses are
    /// excluded from `list next` / `list blocked`, and dependencies in terminal
    /// status satisfy "depends_on". Falls back to ["done", "archived"] when empty
    /// (for backward compat with pre-task-106 configs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terminal: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TicketConfig {
    #[serde(default = "default_id_prefix")]
    pub id_prefix: String,
    #[serde(default = "default_milestone_prefix")]
    pub milestone_prefix: String,
    /// Slug prefix for documentation entities (`doc-1`, `doc-2`, …).
    #[serde(default = "default_doc_prefix")]
    pub doc_prefix: String,
    /// Slug prefix for decision entities (`decision-1`, `decision-2`, …).
    #[serde(default = "default_decision_prefix")]
    pub decision_prefix: String,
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
    // task-96: default ticket type when --type is omitted from `ticketry new`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_type: Option<String>,
}

fn default_id_prefix() -> String {
    "task".to_string()
}
fn default_milestone_prefix() -> String {
    "milestone".to_string()
}
fn default_doc_prefix() -> String {
    "doc".to_string()
}
fn default_decision_prefix() -> String {
    "decision".to_string()
}
fn default_location() -> String {
    "work".to_string()
}

impl Default for TicketConfig {
    fn default() -> Self {
        Self {
            id_prefix: default_id_prefix(),
            milestone_prefix: default_milestone_prefix(),
            doc_prefix: default_doc_prefix(),
            decision_prefix: default_decision_prefix(),
            default_location: default_location(),
            definition_of_done: vec![],
            min_body: None,
            default_type: None,
        }
    }
}
