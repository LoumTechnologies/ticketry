use serde::{Deserialize, Serialize};

use super::workflow::Severity;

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
    // task-99: body heading validation rules
    /// Body heading validation rules. When non-empty, ticket bodies are checked
    /// for required Markdown headings using a proper parser.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub body_rules: Vec<BodyRule>,
}

// ============================================================================
// Body heading validation rules (task-99)
//
// Optional `[[ticket_types.body_rules]]` entries in `.ticketry.toml`. Each
// entry specifies a required Markdown heading and a severity. Validation uses
// pulldown-cmark so headings inside fenced code blocks are excluded.
// ============================================================================

/// A single body validation rule for a ticket type.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BodyRule {
    /// Rule kind. Currently only `"required_heading"` is supported.
    #[serde(rename = "type")]
    pub rule_type: BodyRuleType,
    /// The heading text to require (case-insensitive match).
    pub heading: String,
    /// ATX heading level: 1 = `#`, 2 = `##`, etc.
    pub level: u8,
    /// Severity of a violation. Defaults to [`Severity::Error`].
    #[serde(default)]
    pub severity: Severity,
}

/// Closed enum of supported body rule kinds.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BodyRuleType {
    /// Requires a Markdown heading with the specified text at the specified level.
    RequiredHeading,
}

// ============================================================================
// End body heading validation rules (task-99)
// ============================================================================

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
