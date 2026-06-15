use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// One acceptance-criteria item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcItem {
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Critical,
    High,
    Medium,
    Low,
}

impl std::fmt::Display for Priority {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Priority::Critical => write!(f, "critical"),
            Priority::High => write!(f, "high"),
            Priority::Medium => write!(f, "medium"),
            Priority::Low => write!(f, "low"),
        }
    }
}

impl std::str::FromStr for Priority {
    type Err = String;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "critical" => Ok(Priority::Critical),
            "high" => Ok(Priority::High),
            "medium" => Ok(Priority::Medium),
            "low" => Ok(Priority::Low),
            other => Err(format!("Unknown priority: {other}")),
        }
    }
}

/// All fields stored in YAML frontmatter.
/// `id` is a UUID (canonical identifier), `slug` is a human-readable label.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Frontmatter {
    pub id: String,
    /// Human-readable label (e.g. "task-1"). May collide across branches — resolvable via UUID.
    /// Defaults to empty string; parser fills it from `id` when missing for backward compatibility.
    #[serde(default)]
    pub slug: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_milestone: bool,

    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// IDs of milestones this ticket belongs to (only used on non-milestone tickets).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub milestones: Vec<String>,
    /// Generalized many-to-many relations. Keyed by relation name (e.g. "contains");
    /// each value is the list of source/container UUIDs. Lives on the contained ticket,
    /// mirroring `milestones`. Milestones are migrated to this system in task-95;
    /// for now both representations coexist.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub relations: std::collections::BTreeMap<String, Vec<String>>,
    /// IDs of tickets that must be completed before this one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acceptance_criteria: Vec<AcItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket_type: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,

    /// Catch-all for arbitrary user-defined YAML fields. Preserved across
    /// round-trips (parse → serialize) so custom metadata is never lost.
    #[serde(flatten)]
    pub extra: HashMap<String, serde_yaml::Value>,
}

/// A fully resolved ticket combining frontmatter fields and runtime context.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ticket {
    // From YAML frontmatter
    pub id: String,
    /// Human-readable label (e.g. "task-1").
    pub slug: String,
    pub status: String,
    pub parent_id: Option<String>,
    pub is_milestone: bool,
    pub title: String,
    pub assignee: Option<String>,
    pub labels: Vec<String>,
    pub milestones: Vec<String>,
    /// Generalized many-to-many relations (relation name → source/container UUIDs).
    pub relations: std::collections::BTreeMap<String, Vec<String>>,
    pub depends_on: Vec<String>,
    pub priority: Option<Priority>,
    pub acceptance_criteria: Vec<AcItem>,
    pub plan: Option<String>,
    pub notes: Vec<String>,
    pub final_summary: Option<String>,
    pub references: Vec<String>,
    pub ticket_type: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,

    /// Arbitrary user-defined fields from YAML frontmatter. Preserved across
    /// round-trips (parse → render) so custom metadata is never lost.
    pub extra: HashMap<String, serde_yaml::Value>,

    // Runtime context (not in frontmatter)
    pub path: PathBuf,
    pub branch: String,

    // Markdown body (everything after the closing ---)
    pub description: String,
}
