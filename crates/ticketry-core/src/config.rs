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
    #[serde(default)]
    pub workflow: WorkflowConfig,
}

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

/// The `[workflow]` table. Holds declarative workflow rules (task-79) and
/// reactive automations (task-84).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct WorkflowConfig {
    /// Transition guards: `[[workflow.rules]]` entries.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<WorkflowRule>,
    /// Reactive automations: `[[workflow.automations]]` entries.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub automations: Vec<Automation>,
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
    #[serde(alias = "warning")]
    Warn,
}

/// A single condition over a ticket field or status. Shared vocabulary used by
/// both workflow rules (task-79) and automations (task-84).
///
/// Rule conditions inspect a `field` (with `present`/`eq`/`one_of`). Automation
/// conditions may instead inspect `status` directly. `becomes` is reserved for
/// automation triggers and is accepted here so the vocabulary stays unified.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    /// The ticket field this condition inspects. Omitted for status conditions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,

    /// The ticket status this condition matches (automation filters).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,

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

// ============================================================================
// Workflow automations (task-84)
//
// Reactive follow-on actions for `[[workflow.automations]]` in `.ticketry.toml`.
// Unlike rules (which block), automations fire after a mutation succeeds. The
// optional `condition` filter reuses the shared `Condition` vocabulary above.
// The full vocabulary is documented in `docs/workflow-automations.md`.
// ============================================================================

fn default_enabled() -> bool {
    true
}

/// TOML fragment appended by `ticketry init` with the three built-in automations
/// that replace the former hardcoded auto-derive logic (task-86).
pub const DEFAULT_AUTOMATIONS_TOML: &str = r#"
[[workflow.automations]]
code = "auto-close-parent"
enabled = true
when = { status_becomes = "done" }
then = { on = "parent", set_status = "done" }

[[workflow.automations]]
code = "auto-close-milestone"
enabled = true
when = { status_becomes = "done" }
then = { on = "relation_sources", relation = "contains", set_status = "done" }

[[workflow.automations]]
code = "unblock-dependents"
enabled = true
when = { status_becomes = "done" }
then = { on = "dependents", set_status = "todo" }
"#;

/// A single reactive automation.
///
/// After a mutation succeeds, if `when` matches the change and the optional
/// `condition` holds, `then` is applied. Automations *extend* a mutation;
/// unlike rules they never block it.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Automation {
    /// Stable identifier for diagnostics and `then`-loop detection.
    pub code: String,
    /// When `false`, the automation is skipped. Defaults to `true`.
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    /// The event that fires this automation.
    pub when: Trigger,
    /// Optional filter on the mutated ticket. Uses the shared [`Condition`]
    /// vocabulary (field- or status-based).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<Condition>,
    /// The follow-on action to apply.
    pub then: Action,
}

/// The event that fires an automation (`when`).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged, deny_unknown_fields)]
pub enum Trigger {
    /// `{ status_becomes = "done" }` — fires when status transitions to a value.
    StatusBecomes { status_becomes: String },
    /// `{ field = "x", becomes = <value> }` — fires when a field is set to a value.
    FieldBecomes { field: String, becomes: toml::Value },
    /// `{ field = "x", becomes_present = true }` — fires when a field goes from
    /// absent to present.
    FieldBecomesPresent {
        field: String,
        becomes_present: bool,
    },
}

/// The ticket(s) an action applies to (`on`).
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// The ticket that was mutated. This is the default when `on` is omitted.
    #[default]
    Current,
    /// The parent ticket (covers auto-close-parent).
    Parent,
    /// Every ticket that depends on the current one (covers unblock-dependents).
    Dependents,
    /// Tickets that reference the current one via a named relation, e.g. a
    /// milestone that `contains` it (covers auto-close-milestone). The relation
    /// name is given by the action's `relation` key.
    RelationSources,
}

/// The follow-on action an automation applies (`then`).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged, deny_unknown_fields)]
pub enum Action {
    /// `{ [on = ...] [relation = ...] set_status = "done" }`
    SetStatus {
        #[serde(default)]
        on: Target,
        /// Required only when `on = "relation_sources"`; names the relation.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        relation: Option<String>,
        set_status: String,
    },
    /// `{ [on = ...] [relation = ...] set_field = "x", value = <v> }`
    SetField {
        #[serde(default)]
        on: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        relation: Option<String>,
        set_field: String,
        value: toml::Value,
    },
}

// ============================================================================
// End workflow automations (task-84)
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
        assert_eq!(cfg.ticket.doc_prefix, "doc");
        assert_eq!(cfg.ticket.decision_prefix, "decision");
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
    fn body_rules_parse_warning_alias_and_default_error() {
        let toml_src = with_types(
            r#"
[[ticket_types]]
name = "task"
prefix = "task"

  [[ticket_types.body_rules]]
  type = "required_heading"
  heading = "Goals"
  level = 2

  [[ticket_types.body_rules]]
  type = "required_heading"
  heading = "Risks"
  level = 3
  severity = "warning"
"#,
        );

        let cfg: Config = toml::from_str(&toml_src).expect("body rules should parse");
        let rules = &cfg.ticket_types[0].body_rules;

        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].rule_type, BodyRuleType::RequiredHeading);
        assert_eq!(rules[0].heading, "Goals");
        assert_eq!(rules[0].level, 2);
        assert_eq!(rules[0].severity, Severity::Error);
        assert_eq!(rules[1].heading, "Risks");
        assert_eq!(rules[1].level, 3);
        assert_eq!(rules[1].severity, Severity::Warn);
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

#[cfg(test)]
mod workflow_tests {
    use super::*;

    /// Parse a `[workflow]` fragment as part of a full config.
    fn parse(toml_str: &str) -> std::result::Result<Config, toml::de::Error> {
        let base = "[statuses]\nlist = [\"todo\", \"done\"]\ndefault = \"todo\"\n\n";
        toml::from_str(&format!("{base}{toml_str}"))
    }

    #[test]
    fn parses_enabled_flag_on_automation() {
        let cfg = parse(
            r#"
            [[workflow.automations]]
            code = "off-by-default"
            enabled = false
            when = { status_becomes = "done" }
            then = { set_status = "archived" }
            "#,
        )
        .expect("enabled flag should parse");
        assert!(!cfg.workflow.automations[0].enabled);
    }

    #[test]
    fn automation_enabled_defaults_true() {
        let cfg = parse(
            r#"
            [[workflow.automations]]
            code = "on-by-default"
            when = { status_becomes = "done" }
            then = { set_status = "archived" }
            "#,
        )
        .expect("automation without enabled should parse");
        assert!(cfg.workflow.automations[0].enabled);
    }

    #[test]
    fn default_automations_toml_parses() {
        let cfg = parse(DEFAULT_AUTOMATIONS_TOML).expect("default automations should parse");
        assert_eq!(cfg.workflow.automations.len(), 3);
        assert_eq!(cfg.workflow.automations[0].code, "auto-close-parent");
        assert_eq!(cfg.workflow.automations[1].code, "auto-close-milestone");
        assert_eq!(cfg.workflow.automations[2].code, "unblock-dependents");
    }

    #[test]
    fn parses_sample_automations() {
        let cfg = parse(
            r#"
            [[workflow.automations]]
            code = "auto-close-parent"
            when = { status_becomes = "done" }
            then = { on = "parent", set_status = "done" }

            [[workflow.automations]]
            code = "field-trigger"
            when = { field = "priority", becomes = "p0" }
            condition = { status = "todo" }
            then = { set_status = "in-progress" }
            "#,
        )
        .expect("sample automations should parse");

        let autos = &cfg.workflow.automations;
        assert_eq!(autos.len(), 2);
        assert_eq!(autos[0].code, "auto-close-parent");
        assert_eq!(
            autos[0].when,
            Trigger::StatusBecomes {
                status_becomes: "done".into()
            }
        );
        assert!(autos[0].condition.is_none());
        assert_eq!(
            autos[1].condition,
            Some(Condition {
                status: Some("todo".into()),
                ..Default::default()
            })
        );
    }

    #[test]
    fn parses_every_on_target() {
        let cfg = parse(
            r#"
            [[workflow.automations]]
            code = "current"
            when = { status_becomes = "done" }
            then = { set_status = "archived" }

            [[workflow.automations]]
            code = "parent"
            when = { status_becomes = "done" }
            then = { on = "parent", set_status = "done" }

            [[workflow.automations]]
            code = "dependents"
            when = { status_becomes = "done" }
            then = { on = "dependents", set_status = "todo" }

            [[workflow.automations]]
            code = "relation"
            when = { status_becomes = "done" }
            then = { on = "relation_sources", relation = "contains", set_status = "done" }
            "#,
        )
        .expect("all on-targets should parse");

        let targets: Vec<Target> = cfg
            .workflow
            .automations
            .iter()
            .map(|a| match &a.then {
                Action::SetStatus { on, .. } => *on,
                Action::SetField { on, .. } => *on,
            })
            .collect();
        assert_eq!(
            targets,
            vec![
                Target::Current,
                Target::Parent,
                Target::Dependents,
                Target::RelationSources,
            ]
        );
    }

    #[test]
    fn parses_field_present_trigger_and_set_field_action() {
        let cfg = parse(
            r#"
            [[workflow.automations]]
            code = "stamp-owner"
            when = { field = "assignee", becomes_present = true }
            then = { set_field = "triaged", value = true }
            "#,
        )
        .expect("becomes_present trigger and set_field action should parse");

        let auto = &cfg.workflow.automations[0];
        assert_eq!(
            auto.when,
            Trigger::FieldBecomesPresent {
                field: "assignee".into(),
                becomes_present: true,
            }
        );
        assert!(matches!(auto.then, Action::SetField { .. }));
    }

    #[test]
    fn unknown_field_is_rejected() {
        let err = parse(
            r#"
            [[workflow.automations]]
            code = "bad"
            when = { status_becomes = "done" }
            then = { set_status = "done" }
            oops = "unexpected"
            "#,
        )
        .expect_err("unknown automation field must be rejected at load time");
        assert!(err.to_string().contains("oops") || err.to_string().contains("unknown"));
    }

    #[test]
    fn missing_workflow_table_defaults_empty() {
        let cfg = parse("").expect("config without [workflow] should load");
        assert!(cfg.workflow.automations.is_empty());
    }
}
