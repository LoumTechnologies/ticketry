use serde::{Deserialize, Serialize};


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
    pub(crate) fn condition_slots(&self) -> usize {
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
