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
    pub ticket_types: Vec<TicketTypeConfig>,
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
// Ticket types (task-90)
//
// Schema for the optional `[[ticket_types]]` array in `.ticketry.toml`. Each
// entry describes a custom ticket type: its slug prefix, hierarchy rules,
// named relations, and a per-type field schema. When no entries are present,
// ticketry behaves exactly as before (a single implicit `task` type with no
// restrictions) — see `docs/ticket-types.md` for the full design and examples.
// ============================================================================

/// A custom ticket type, e.g. `epic`, `task`, `bug`, or `milestone`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TicketTypeConfig {
    /// Type identifier, e.g. `"epic"`. Unique across all types.
    pub name: String,
    /// Slug prefix for tickets of this type, e.g. `"epic"` → `epic-1`.
    /// Replaces the global `ticket.id_prefix` for this type.
    pub prefix: String,
    /// Type names that may point to this type via `parent_id`. Authoritative
    /// direction for hierarchy enforcement.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_children: Vec<String>,
    /// Type names this type may point to via `parent_id`. Derived from other
    /// types' `allowed_children`; may be specified for clarity/override.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_parents: Vec<String>,
    /// Named many-to-many associations to other types.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relations: Vec<RelationConfig>,
    /// Per-type custom field schema.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<FieldConfig>,
}

/// A named many-to-many association between ticket types.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RelationConfig {
    /// Relation name, e.g. `"contains"` or `"blocks"`.
    pub name: String,
    /// Type names this relation may target.
    pub target_types: Vec<String>,
    /// Cardinality. Always `many-to-many` for now.
    #[serde(default)]
    pub direction: RelationDirection,
}

/// Relation cardinality. Closed enum: unknown values error at load time.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum RelationDirection {
    #[default]
    ManyToMany,
}

/// A single entry in a ticket type's field schema.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FieldConfig {
    /// Field name as stored in ticket frontmatter.
    pub name: String,
    /// Value type. Closed enum: unknown values error at load time.
    #[serde(rename = "type")]
    pub field_type: FieldType,
    /// Whether the field must be present on tickets of this type.
    #[serde(default)]
    pub required: bool,
    /// Human-readable description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Permitted values, for `enum` fields.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_values: Vec<String>,
    /// Regex the value must match, for `string` fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
}

/// Exhaustive set of field value types. Unknown values error at load time
/// (this is a closed enum, so serde rejects any other string).
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FieldType {
    String,
    Boolean,
    Integer,
    Date,
    Enum,
    List,
}

impl Config {
    /// Load from `{repo_root}/.ticketry.toml`.
    pub fn load(repo_root: &Path) -> Result<Self> {
        let path = repo_root.join(".ticketry.toml");
        let content = std::fs::read_to_string(&path)
            .map_err(|e| Error::Config(format!("Cannot read {}: {}", path.display(), e)))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = r#"
[statuses]
list = ["todo", "done"]
default = "todo"
"#;

    fn with_types(types: &str) -> String {
        format!("{MINIMAL}{types}")
    }

    #[test]
    fn empty_config_is_backward_compatible() {
        // No [[ticket_types]] → parses fine and yields an empty list.
        let cfg: Config = toml::from_str(MINIMAL).expect("minimal config should parse");
        assert!(cfg.ticket_types.is_empty());
    }

    #[test]
    fn sample_config_parses_into_ticket_types() {
        let toml_src = with_types(
            r#"
[[ticket_types]]
name = "epic"
prefix = "epic"
allowed_children = ["task", "bug"]

  [[ticket_types.relations]]
  name = "contains"
  target_types = ["task"]

  [[ticket_types.fields]]
  name = "priority"
  type = "enum"
  required = true
  allowed_values = ["low", "high"]

[[ticket_types]]
name = "task"
prefix = "task"

  [[ticket_types.fields]]
  name = "estimate"
  type = "integer"

  [[ticket_types.fields]]
  name = "ref"
  type = "string"
  pattern = "^[A-Z]+-[0-9]+$"
"#,
        );

        let cfg: Config = toml::from_str(&toml_src).expect("sample config should parse");
        assert_eq!(cfg.ticket_types.len(), 2);

        let epic = &cfg.ticket_types[0];
        assert_eq!(epic.name, "epic");
        assert_eq!(epic.prefix, "epic");
        assert_eq!(epic.allowed_children, ["task", "bug"]);
        assert_eq!(epic.relations.len(), 1);
        assert_eq!(epic.relations[0].name, "contains");
        assert_eq!(epic.relations[0].direction, RelationDirection::ManyToMany);
        assert_eq!(epic.fields[0].field_type, FieldType::Enum);
        assert!(epic.fields[0].required);
        assert_eq!(epic.fields[0].allowed_values, ["low", "high"]);

        let task = &cfg.ticket_types[1];
        assert!(task.allowed_children.is_empty());
        assert!(task.relations.is_empty());
        assert_eq!(task.fields[0].field_type, FieldType::Integer);
        assert_eq!(task.fields[1].pattern.as_deref(), Some("^[A-Z]+-[0-9]+$"));
    }

    #[test]
    fn unknown_field_type_errors_at_load_time() {
        let toml_src = with_types(
            r#"
[[ticket_types]]
name = "task"
prefix = "task"

  [[ticket_types.fields]]
  name = "weird"
  type = "float"
"#,
        );
        let result: std::result::Result<Config, _> = toml::from_str(&toml_src);
        assert!(
            result.is_err(),
            "unknown field type `float` must be rejected"
        );
    }

    #[test]
    fn unknown_key_errors_at_load_time() {
        // deny_unknown_fields guards against typos / stale schema keys.
        let toml_src = with_types(
            r#"
[[ticket_types]]
name = "task"
prefix = "task"
allowd_children = ["bug"]
"#,
        );
        let result: std::result::Result<Config, _> = toml::from_str(&toml_src);
        assert!(result.is_err(), "unknown key `allowd_children` must error");
    }
}
