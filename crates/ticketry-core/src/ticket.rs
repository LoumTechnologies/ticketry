use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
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
    /// A `BTreeMap` (rather than `HashMap`) keeps the flattened keys in
    /// sorted order, so re-serializing unchanged data never reshuffles
    /// custom fields (see `relations`, which uses `BTreeMap` for the same
    /// reason).
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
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
    /// `BTreeMap` for deterministic (sorted) key order — see `Frontmatter::extra`.
    pub extra: BTreeMap<String, serde_yaml::Value>,

    // Runtime context (not in frontmatter)
    pub path: PathBuf,
    pub branch: String,

    // Markdown body (everything after the closing ---)
    pub description: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    /// Build a `Frontmatter` whose `extra` map is populated in an order that
    /// does NOT match sorted key order, so a `HashMap` would be free to emit
    /// the keys in some other (hash-seed-dependent) order.
    fn frontmatter_with_scrambled_extra() -> Frontmatter {
        let ts = Utc.with_ymd_and_hms(2026, 7, 10, 0, 0, 0).unwrap();
        let mut extra = BTreeMap::new();
        // Insert deliberately out of alphabetical order.
        for key in ["zulu", "mike", "alpha", "delta", "november", "bravo"] {
            extra.insert(
                key.to_string(),
                serde_yaml::Value::String(format!("value-{key}")),
            );
        }
        Frontmatter {
            id: "11111111-1111-1111-1111-111111111111".to_string(),
            slug: "task-1".to_string(),
            status: "todo".to_string(),
            parent_id: None,
            is_milestone: false,
            title: "Determinism".to_string(),
            assignee: None,
            labels: vec![],
            milestones: vec![],
            relations: BTreeMap::new(),
            depends_on: vec![],
            priority: None,
            acceptance_criteria: vec![],
            plan: None,
            notes: vec![],
            final_summary: None,
            references: vec![],
            ticket_type: None,
            created_at: ts,
            updated_at: ts,
            extra,
        }
    }

    /// A ticket with multiple custom (`extra`) fields must serialize to the
    /// exact same YAML on every call, and the flattened custom keys must appear
    /// in sorted order. This guards against the `HashMap`-order regression that
    /// produced noisy git diffs on every frontmatter rewrite (task-184).
    #[test]
    fn extra_fields_serialize_in_stable_sorted_order() {
        let fm = frontmatter_with_scrambled_extra();

        // Repeated serialization is byte-for-byte identical.
        let first = serde_yaml::to_string(&fm).unwrap();
        for _ in 0..16 {
            assert_eq!(
                serde_yaml::to_string(&fm).unwrap(),
                first,
                "serialization must be deterministic across repeated calls"
            );
        }

        // The custom keys appear in sorted (BTreeMap) order.
        let positions: Vec<usize> = ["alpha", "bravo", "delta", "mike", "november", "zulu"]
            .iter()
            .map(|k| {
                first
                    .find(&format!("{k}:"))
                    .unwrap_or_else(|| panic!("missing key {k} in:\n{first}"))
            })
            .collect();
        let mut sorted = positions.clone();
        sorted.sort_unstable();
        assert_eq!(
            positions, sorted,
            "custom fields must serialize in sorted key order:\n{first}"
        );
    }

    /// A full parse → serialize round-trip must be a fixed point: re-parsing the
    /// serialized form and serializing again yields identical bytes, so an
    /// unchanged ticket never reshuffles its custom fields on rewrite.
    #[test]
    fn round_trip_serialization_is_a_stable_fixed_point() {
        let fm = frontmatter_with_scrambled_extra();
        let once = serde_yaml::to_string(&fm).unwrap();
        let reparsed: Frontmatter = serde_yaml::from_str(&once).unwrap();
        let twice = serde_yaml::to_string(&reparsed).unwrap();
        assert_eq!(
            once, twice,
            "round-tripping frontmatter must be a fixed point"
        );
        assert_eq!(
            reparsed.extra.len(),
            6,
            "all custom fields survive the round-trip"
        );
    }
}
