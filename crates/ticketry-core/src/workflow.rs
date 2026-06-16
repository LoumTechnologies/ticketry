//! Workflow evaluation: rule guards and automation firing.
//!
//! This module implements two orthogonal evaluation kernels:
//!
//! 1. [`evaluate_rules`] — a **pure** side-effect-free function that checks
//!    transition guards and returns [`RuleViolation`]s. No I/O, no DB access.
//!    Called *before* a mutation to block disallowed transitions.
//!
//! 2. [`fire_automations`] — an **effectful** function (DB access allowed) that
//!    resolves automation targets and returns [`AutomationEffect`]s. Called
//!    *after* a mutation succeeds. Effects are returned, not applied — the
//!    caller (task-87) applies them and prints the formatted output.
//!
//! # Caller print format
//!
//! After applying each `AutomationEffect`, the mutation command prints:
//!
//! ```text
//!   ↳ <slug>: <action> (auto: <code>)
//! ```
//!
//! where `<action>` is e.g. `set_status=done` or `set_field=priority=high`, and
//! `<code>` is the automation's machine-readable identifier.
//!
//! # Chain depth limit
//!
//! Automations may cascade: an effect on ticket B can itself trigger automations
//! on ticket C. [`fire_automations`] recurses up to **depth 3** (i.e., the
//! original mutation is depth 0; direct effects are depth 1; their cascades are
//! depth 2; and one further level is depth 3). At depth 3 no further cascades
//! are emitted. This prevents infinite loops on legitimate multi-level cascades
//! such as `task done → parent done → milestone done` while bounding execution.
//!
//! # Field-access contract
//!
//! The rule evaluator never touches the filesystem or a [`crate::Ticket`] directly.
//! Instead the caller supplies the ticket's *current* field values as a
//! `&BTreeMap<String, serde_json::Value>` (see [`TicketFields`]). This was a
//! deliberate design choice:
//!
//! * **Purity / testability.** A plain map is trivial to construct in a unit
//!   test and carries no runtime context (`path`, `branch`, body text) that the
//!   evaluator has no business reading.
//! * **Lossless, comparable values.** `serde_json::Value` is an ordered,
//!   `PartialEq` scalar model that both `serde_yaml::Value` (frontmatter) and
//!   `toml::Value` (rule literals) convert into via serde, so comparing a
//!   ticket field against a rule literal needs only a thin scalar bridge.
//! * **Caller-owned projection.** Wiring tickets into this map (typed
//!   frontmatter fields + the `extra` catch-all) is the responsibility of the
//!   mutation/health callers (task-81 / task-82), keeping this kernel agnostic
//!   to the storage model.
//!
//! A *missing* field key, or a key whose value is JSON `null`, is treated as
//! **not present**. Unknown fields never panic — they are simply absent.

use std::collections::BTreeMap;

use serde_json::Value as JsonValue;

use crate::config::{Action, Automation, Condition, Severity, Target, Trigger, WorkflowRule};
use crate::db::Database;
use crate::error::Result;

/// A read-only view of a ticket's current field values, keyed by field name.
///
/// Callers project a ticket's typed frontmatter fields and its `extra`
/// catch-all into this map. Absent keys (and explicit `null` values) are
/// treated as "field not present".
pub type TicketFields = BTreeMap<String, JsonValue>;

/// A change a caller is proposing to apply to a ticket.
///
/// Only [`ProposedChange::StatusTransition`] can trigger `on_transition_to`
/// rules. [`ProposedChange::FieldSet`] is modelled for completeness and future
/// field-level guards, but current workflow rules are all status-transition
/// guards, so a `FieldSet` produces no violations today.
#[derive(Debug, Clone, PartialEq)]
pub enum ProposedChange {
    /// A status change from `from` to `to`. Triggers rules whose
    /// `on_transition_to` equals `to`.
    StatusTransition { from: String, to: String },
    /// A single field being set to `value`. Does **not** trigger
    /// `on_transition_to` rules.
    FieldSet { name: String, value: JsonValue },
}

/// A single rule violation produced by [`evaluate_rules`].
///
/// Workflow violations always require human action, so `fixable` is always
/// `false` — there is no automatic remediation for a blocked transition.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleViolation {
    /// The offending rule's machine-readable `code`.
    pub code: String,
    /// The rule's user-facing `message`.
    pub message: String,
    /// Whether the violation blocks (`Error`) or merely warns (`Warn`).
    pub severity: Severity,
    /// Always `false`: workflow violations are never auto-fixable.
    pub fixable: bool,
}

/// Evaluate `rules` against a `proposed_change` over a ticket's `fields`.
///
/// Returns **every** matching violation (not just the first). The function is
/// pure: it performs no I/O, no allocation on the zero-violation path beyond the
/// returned empty `Vec` (which itself does not allocate), and depends only on
/// its arguments.
///
/// Triggering semantics:
/// * [`ProposedChange::StatusTransition { to, .. }`] fires a rule iff
///   `rule.on_transition_to == to`.
/// * [`ProposedChange::FieldSet`] fires no `on_transition_to` rules.
///
/// Once a rule fires, it is *violated* when its condition slot fails:
/// * `require` — the single condition must hold, else violation.
/// * `require_all` — **all** conditions must hold (logical AND), else violation.
/// * `forbid_if` — the condition must **not** hold, else violation.
///
/// A rule with none of the three slots set can never be violated and is skipped
/// (config load-time validation enforces exactly-one, so this is defensive).
pub fn evaluate_rules(
    fields: &TicketFields,
    proposed_change: &ProposedChange,
    rules: &[WorkflowRule],
) -> Vec<RuleViolation> {
    let target_status = match proposed_change {
        ProposedChange::StatusTransition { to, .. } => to.as_str(),
        // Field sets never trigger transition guards.
        ProposedChange::FieldSet { .. } => return Vec::new(),
    };

    let mut violations = Vec::new();
    for rule in rules {
        if rule.on_transition_to != target_status {
            continue;
        }
        if rule_is_violated(rule, fields) {
            violations.push(RuleViolation {
                code: rule.code.clone(),
                message: rule.message.clone(),
                severity: rule.severity,
                fixable: false,
            });
        }
    }
    violations
}

/// Determine whether a *fired* rule is violated by the current `fields`.
fn rule_is_violated(rule: &WorkflowRule, fields: &TicketFields) -> bool {
    if let Some(cond) = &rule.require {
        // Block unless the condition holds.
        return !condition_holds(cond, fields);
    }
    if let Some(conds) = &rule.require_all {
        // Block unless *all* conditions hold (AND).
        return !conds.iter().all(|c| condition_holds(c, fields));
    }
    if let Some(cond) = &rule.forbid_if {
        // Block if the condition holds.
        return condition_holds(cond, fields);
    }
    // No condition slot set: cannot be violated.
    false
}

/// Evaluate a single condition against the ticket fields.
///
/// A condition inspects the field named by `cond.field`. The `status`, and
/// `becomes` keys are part of the shared automation vocabulary and are ignored
/// by workflow-rule evaluation. A condition with no `field` (and thus nothing to
/// inspect) does not hold.
fn condition_holds(cond: &Condition, fields: &TicketFields) -> bool {
    let Some(field_name) = cond.field.as_deref() else {
        // Status / automation-only conditions are not meaningful for rules.
        return false;
    };

    let value = lookup(fields, field_name);

    // `present` matcher.
    if let Some(want_present) = cond.present {
        return value.is_some() == want_present;
    }

    // `eq` matcher.
    if let Some(expected) = &cond.eq {
        return match value {
            Some(actual) => scalar_eq(actual, expected),
            None => false,
        };
    }

    // `one_of` matcher (case-insensitive for string fields).
    if let Some(options) = &cond.one_of {
        return match value {
            Some(actual) => options.iter().any(|opt| scalar_eq(actual, opt)),
            None => false,
        };
    }

    // No matcher set (e.g. an automation-only `becomes`): does not hold for
    // rule evaluation.
    false
}

/// Look up a field, treating an explicit JSON `null` as absent.
fn lookup<'a>(fields: &'a TicketFields, name: &str) -> Option<&'a JsonValue> {
    match fields.get(name) {
        Some(JsonValue::Null) | None => None,
        Some(v) => Some(v),
    }
}

/// Compare a ticket field value (`serde_json`) against a rule literal
/// (`toml::Value`).
///
/// String comparisons are **case-insensitive**; all other scalar kinds compare
/// by value. Cross-kind comparisons (e.g. string vs. bool) never match.
fn scalar_eq(actual: &JsonValue, expected: &toml::Value) -> bool {
    match (actual, expected) {
        // Case-insensitive string equality.
        (JsonValue::String(a), toml::Value::String(b)) => a.eq_ignore_ascii_case(b),

        // Booleans.
        (JsonValue::Bool(a), toml::Value::Boolean(b)) => a == b,

        // Integers.
        (JsonValue::Number(a), toml::Value::Integer(b)) => a.as_i64() == Some(*b),

        // Floats (and integer-as-float). Compare via f64.
        (JsonValue::Number(a), toml::Value::Float(b)) => a.as_f64() == Some(*b),

        // Datetimes / arrays / tables have no scalar field analogue: compare by
        // their string rendering as a last resort so a literal datetime can
        // still match a string-stored field, case-insensitively.
        (JsonValue::String(a), toml::Value::Datetime(b)) => a.eq_ignore_ascii_case(&b.to_string()),

        _ => false,
    }
}

// ============================================================================
// Automation evaluator and executor (task-85)
// ============================================================================

/// The maximum automation cascade depth.  When [`fire_automations`] is called
/// at depth ≥ this limit it returns immediately with no effects.
///
/// Concretely, with `CHAIN_DEPTH_LIMIT = 3`:
///
/// | Caller depth | What it processes           | Emits? |
/// |---|---|---|
/// | 0            | original mutated ticket     | yes    |
/// | 1            | 1st-level cascade targets   | yes    |
/// | 2            | 2nd-level cascade targets   | yes    |
/// | 3            | suppressed — limit reached  | no     |
///
/// This allows chains of depth ≤ 2 (e.g. `task done → parent done →
/// milestone done`) while bounding execution.
const CHAIN_DEPTH_LIMIT: u8 = 3;

/// The event that triggered automation evaluation — what just changed on the
/// mutated ticket.
#[derive(Debug, Clone, PartialEq)]
pub enum AutomationEvent {
    /// The ticket's `status` field was set to `new_status`.
    StatusBecame { new_status: String },
    /// A non-status field was set to a new value.
    FieldBecame {
        field: String,
        new_value: toml::Value,
    },
    /// A field that was previously absent (or null) is now present.
    FieldBecamePresent { field: String },
}

/// A resolved side-effect returned by [`fire_automations`].
///
/// The executor returns effects; it does **not** apply them. The caller
/// (mutation command, task-87) applies each effect and prints:
///
/// ```text
///   ↳ <slug>: <action> (auto: <code>)
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct AutomationEffect {
    /// UUID of the ticket the action should be applied to.
    pub target_id: String,
    /// The action to perform on `target_id`.
    pub action: Action,
    /// The `code` of the automation that produced this effect (for display).
    pub automation_code: String,
}

/// Resolve and return all automation effects triggered by `event` on `ticket_id`.
///
/// Effects are **returned, not applied**.  The caller applies them (writing
/// ticket files and upserting the DB) before passing the resulting
/// `AutomationEvent`s back to cascade to the next depth level.
///
/// # Arguments
///
/// * `ticket_id`   — UUID of the ticket that was mutated.
/// * `ticket_fields` — current field values of the mutated ticket (post-mutation).
///   Used to evaluate optional `condition` filters.
/// * `event`       — what changed (status, field set, field became present).
/// * `automations` — the full ordered `[[workflow.automations]]` list.
/// * `db`          — database handle for resolving `parent`, `dependents`, and
///   `relation_sources` targets.
/// * `branch`      — current git branch (used for all DB lookups).
///
/// # Chain depth
///
/// Pass `depth = 0` for the initial call.  The function recurses internally up
/// to [`CHAIN_DEPTH_LIMIT`].  Callers should not pass a non-zero depth; the
/// parameter is threaded through internal recursion only.
#[allow(clippy::too_many_arguments)]
pub fn fire_automations(
    ticket_id: &str,
    ticket_fields: &TicketFields,
    event: &AutomationEvent,
    automations: &[Automation],
    db: &Database,
    branch: &str,
    depth: u8,
    config: &crate::Config,
) -> Result<Vec<AutomationEffect>> {
    // At or beyond the depth limit: return no effects and do not cascade
    // further.  This prevents unbounded recursion on legitimate cascades
    // (e.g. task done → parent done → milestone done) and truly circular ones.
    if depth >= CHAIN_DEPTH_LIMIT {
        return Ok(Vec::new());
    }

    let mut effects: Vec<AutomationEffect> = Vec::new();

    for automation in automations {
        if !automation.enabled {
            continue;
        }

        // Step 1: does the trigger match the event?
        if !trigger_matches(&automation.when, event) {
            continue;
        }

        // Step 2: does the optional condition hold?
        if let Some(cond) = &automation.condition {
            if !automation_condition_holds(cond, ticket_fields, event) {
                continue;
            }
        }

        // Step 3: resolve the target ticket IDs.
        let target_ids = resolve_targets(
            &automation.then,
            &automation.code,
            ticket_id,
            db,
            branch,
            config,
        )?;

        // Step 4: emit one effect per resolved target.
        for target_id in target_ids {
            effects.push(AutomationEffect {
                target_id,
                action: automation.then.clone(),
                automation_code: automation.code.clone(),
            });
        }
    }

    // Step 5: cascade — for each effect, synthesise the downstream event and
    // recurse at depth + 1.  The depth-limit guard at the top of the next
    // recursive call will stop further propagation once the limit is reached.
    let cascades = collect_cascades(&effects, automations, db, branch, depth, config)?;
    effects.extend(cascades);

    Ok(effects)
}

/// Returns `true` when `trigger` matches the given `event`.
fn trigger_matches(trigger: &Trigger, event: &AutomationEvent) -> bool {
    match (trigger, event) {
        // status_becomes = "<value>"
        (
            Trigger::StatusBecomes { status_becomes },
            AutomationEvent::StatusBecame { new_status },
        ) => status_becomes.eq_ignore_ascii_case(new_status),

        // field = "x", becomes = <value>
        (
            Trigger::FieldBecomes { field, becomes },
            AutomationEvent::FieldBecame {
                field: ev_field,
                new_value,
            },
        ) => field.eq_ignore_ascii_case(ev_field) && toml_values_eq(becomes, new_value),

        // field = "x", becomes_present = true
        (
            Trigger::FieldBecomesPresent {
                field,
                becomes_present,
            },
            AutomationEvent::FieldBecamePresent { field: ev_field },
        ) => {
            // `becomes_present = false` is a valid schema value but semantically
            // means "fires when field disappears" — we match it against future
            // FieldBecameAbsent events (not yet modelled); for now, only fire
            // when both the trigger and the event agree it became *present*.
            *becomes_present && field.eq_ignore_ascii_case(ev_field)
        }

        _ => false,
    }
}

/// Case-insensitive equality for TOML scalar values.
///
/// Strings are compared case-insensitively; all other types use structural
/// equality.  Cross-type comparisons always return `false`.
fn toml_values_eq(a: &toml::Value, b: &toml::Value) -> bool {
    match (a, b) {
        (toml::Value::String(x), toml::Value::String(y)) => x.eq_ignore_ascii_case(y),
        (toml::Value::Boolean(x), toml::Value::Boolean(y)) => x == y,
        (toml::Value::Integer(x), toml::Value::Integer(y)) => x == y,
        (toml::Value::Float(x), toml::Value::Float(y)) => x == y,
        _ => false,
    }
}

/// Evaluate an automation `condition` against the current ticket state.
///
/// Automation conditions extend [`condition_holds`] with status-matching:
/// if `cond.status` is set and `event` is a `StatusBecame`, check the status
/// directly without requiring a `field` key.
fn automation_condition_holds(
    cond: &Condition,
    fields: &TicketFields,
    event: &AutomationEvent,
) -> bool {
    // Status-based condition: `{ status = "done" }`.
    if let Some(expected_status) = &cond.status {
        if let AutomationEvent::StatusBecame { new_status } = event {
            return new_status.eq_ignore_ascii_case(expected_status);
        }
        // status condition requested but the event is not a StatusBecame.
        return false;
    }

    // Field-based condition: delegate to the shared `condition_holds` kernel.
    condition_holds(cond, fields)
}

/// Resolve the set of target ticket IDs for an action.
///
/// Built-in auto-derive automations (`auto-close-parent`, `auto-close-milestone`)
/// delegate to the DB aggregate helpers so the "all siblings/contained tickets
/// done" guards match the former hardcoded logic.
///
/// * `Target::Current`         → `[ticket_id]`
/// * `Target::Parent`          → parent ticket's ID (may be empty if no parent)
/// * `Target::Dependents`      → IDs of all tickets that depend on `ticket_id`
/// * `Target::RelationSources` → IDs returned by `db.get_relation_sources`
fn resolve_targets(
    action: &Action,
    automation_code: &str,
    ticket_id: &str,
    db: &Database,
    branch: &str,
    config: &crate::Config,
) -> Result<Vec<String>> {
    match automation_code {
        "auto-close-parent" => return db.parents_to_auto_close(branch, ticket_id, config),
        "auto-close-milestone" => return db.milestones_to_auto_close(branch, ticket_id, config),
        _ => {}
    }

    let target = match action {
        Action::SetStatus { on, .. } => *on,
        Action::SetField { on, .. } => *on,
    };

    match target {
        Target::Current => Ok(vec![ticket_id.to_string()]),

        Target::Parent => {
            // Look up the ticket's parent_id from the DB.
            match db.get_ticket(ticket_id, branch) {
                Ok(ticket) => Ok(ticket.parent_id.into_iter().collect()),
                Err(crate::error::Error::NotFound(_)) => Ok(Vec::new()),
                Err(e) => Err(e),
            }
        }

        Target::Dependents => db.get_dependents(ticket_id, branch),

        Target::RelationSources => {
            let relation_name = relation_name_for_action(action);
            match relation_name {
                Some(name) => db.get_relation_sources(ticket_id, name, branch),
                None => {
                    // `on = "relation_sources"` without a `relation` key is a
                    // config error; silently return nothing rather than panic.
                    Ok(Vec::new())
                }
            }
        }
    }
}

/// Extract the `relation` name from an action, if present.
fn relation_name_for_action(action: &Action) -> Option<&str> {
    match action {
        Action::SetStatus { relation, .. } => relation.as_deref(),
        Action::SetField { relation, .. } => relation.as_deref(),
    }
}

/// Synthesise cascade effects from a set of already-resolved effects.
///
/// For each effect in `effects`, determine the `AutomationEvent` it would
/// produce, then call `fire_automations` recursively at `depth + 1`.
/// Cascades are appended *after* direct effects, preserving declaration order
/// at each level.
fn collect_cascades(
    effects: &[AutomationEffect],
    automations: &[Automation],
    db: &Database,
    branch: &str,
    depth: u8,
    config: &crate::Config,
) -> Result<Vec<AutomationEffect>> {
    let mut cascades: Vec<AutomationEffect> = Vec::new();
    for effect in effects {
        let downstream_event = action_to_event(&effect.action);
        if let Some(ev) = downstream_event {
            // We need the target's current fields for condition evaluation.
            // Fetch a best-effort snapshot; if the ticket is not in the DB yet
            // (it might not have been applied yet) we use an empty field map.
            let target_fields = db
                .get_ticket(&effect.target_id, branch)
                .ok()
                .map(|t| ticket_to_fields(&t))
                .unwrap_or_default();

            let sub_effects = fire_automations(
                &effect.target_id,
                &target_fields,
                &ev,
                automations,
                db,
                branch,
                depth + 1,
                config,
            )?;
            cascades.extend(sub_effects);
        }
    }
    Ok(cascades)
}

/// Convert an `Action` into the `AutomationEvent` it would produce when applied.
///
/// Used to synthesise cascade events without actually applying mutations.
fn action_to_event(action: &Action) -> Option<AutomationEvent> {
    match action {
        Action::SetStatus { set_status, .. } => Some(AutomationEvent::StatusBecame {
            new_status: set_status.clone(),
        }),
        Action::SetField {
            set_field, value, ..
        } => Some(AutomationEvent::FieldBecame {
            field: set_field.clone(),
            new_value: value.clone(),
        }),
    }
}

/// Apply each automation effect to disk and the DB. Failures on individual
/// effects are logged and skipped; remaining effects still attempt.
pub fn apply_automation_effects(
    effects: &[AutomationEffect],
    db: &Database,
    branch: &str,
) -> Vec<AutomationEffect> {
    let mut applied = Vec::new();
    for effect in effects {
        match apply_automation_effect(effect, db, branch) {
            Ok(()) => applied.push(effect.clone()),
            Err(e) => {
                eprintln!(
                    "Warning: automation '{}' failed on {}: {}",
                    effect.automation_code, effect.target_id, e
                );
            }
        }
    }
    applied
}

/// Write a single automation effect to the target ticket file and re-index it.
pub fn apply_automation_effect(
    effect: &AutomationEffect,
    db: &Database,
    branch: &str,
) -> Result<()> {
    let ticket = db.get_ticket(&effect.target_id, branch)?;
    match &effect.action {
        Action::SetStatus { set_status, .. } => {
            crate::parser::set_status_in_frontmatter(&ticket.path, set_status)?;
            let updated = crate::parser::parse_ticket_file(&ticket.path, branch)?;
            db.upsert_ticket(&updated)?;
        }
        Action::SetField { set_field, .. } => {
            return Err(crate::error::Error::Config(format!(
                "automation set_field on '{}' is not yet supported",
                set_field
            )));
        }
    }
    Ok(())
}

/// Fire configured automations for a post-mutation event, apply each effect,
/// and return the list of effects that were successfully applied.
pub fn run_automations_after_mutation(
    ticket_id: &str,
    ticket_fields: &TicketFields,
    event: &AutomationEvent,
    automations: &[Automation],
    db: &Database,
    branch: &str,
    config: &crate::Config,
) -> Result<Vec<AutomationEffect>> {
    if automations.is_empty() {
        return Ok(Vec::new());
    }
    let effects = fire_automations(
        ticket_id,
        ticket_fields,
        event,
        automations,
        db,
        branch,
        0,
        config,
    )?;
    Ok(apply_automation_effects(&effects, db, branch))
}

/// Project a [`crate::ticket::Ticket`] into a [`TicketFields`] map.
///
/// This mirrors the projection that mutation/health callers perform when
/// calling [`evaluate_rules`]. Only core scalar fields and the `extra` map
/// are included; complex fields (labels, notes, etc.) are omitted because
/// automation conditions only inspect scalar values.
pub fn ticket_to_fields(ticket: &crate::ticket::Ticket) -> TicketFields {
    let mut fields: TicketFields = BTreeMap::new();

    fields.insert(
        "status".to_string(),
        JsonValue::String(ticket.status.clone()),
    );
    fields.insert("title".to_string(), JsonValue::String(ticket.title.clone()));
    fields.insert("slug".to_string(), JsonValue::String(ticket.slug.clone()));

    if let Some(ref assignee) = ticket.assignee {
        fields.insert("assignee".to_string(), JsonValue::String(assignee.clone()));
    }
    if let Some(ref priority) = ticket.priority {
        fields.insert(
            "priority".to_string(),
            JsonValue::String(priority.to_string()),
        );
    }
    if let Some(ref parent_id) = ticket.parent_id {
        fields.insert(
            "parent_id".to_string(),
            JsonValue::String(parent_id.clone()),
        );
    }
    if let Some(ref ticket_type) = ticket.ticket_type {
        fields.insert(
            "ticket_type".to_string(),
            JsonValue::String(ticket_type.clone()),
        );
    }

    // Merge `extra` YAML fields into the map.
    for (k, v) in &ticket.extra {
        if let Ok(json_val) = serde_json::to_value(v) {
            fields.insert(k.clone(), json_val);
        }
    }

    fields
}

// ============================================================================
// End automation evaluator (task-85)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Condition;
    use serde_json::json;

    /// Build a `Condition` inspecting `field` with the given matcher applied via
    /// the closure, keeping the test rules terse.
    fn cond(field: &str) -> Condition {
        Condition {
            field: Some(field.to_string()),
            ..Default::default()
        }
    }

    fn rule_require(code: &str, to: &str, condition: Condition) -> WorkflowRule {
        WorkflowRule {
            code: code.to_string(),
            on_transition_to: to.to_string(),
            require: Some(condition),
            require_all: None,
            forbid_if: None,
            message: format!("{code} message"),
            severity: Severity::Error,
        }
    }

    fn status_to(to: &str) -> ProposedChange {
        ProposedChange::StatusTransition {
            from: "todo".to_string(),
            to: to.to_string(),
        }
    }

    fn fields_of(pairs: &[(&str, JsonValue)]) -> TicketFields {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    #[test]
    fn empty_rule_list_yields_no_violations() {
        let fields = fields_of(&[]);
        let out = evaluate_rules(&fields, &status_to("done"), &[]);
        assert!(out.is_empty());
    }

    #[test]
    fn require_present_match_no_violation() {
        let rule = rule_require(
            "reviewer-required",
            "in-progress",
            Condition {
                present: Some(true),
                ..cond("reviewer")
            },
        );
        let fields = fields_of(&[("reviewer", json!("alice"))]);
        let out = evaluate_rules(&fields, &status_to("in-progress"), &[rule]);
        assert!(
            out.is_empty(),
            "field present -> require holds -> no violation"
        );
    }

    #[test]
    fn require_present_miss_produces_violation() {
        let rule = rule_require(
            "reviewer-required",
            "in-progress",
            Condition {
                present: Some(true),
                ..cond("reviewer")
            },
        );
        let fields = fields_of(&[]); // reviewer absent
        let out = evaluate_rules(&fields, &status_to("in-progress"), &[rule]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].code, "reviewer-required");
        assert_eq!(out[0].severity, Severity::Error);
        assert!(!out[0].fixable);
    }

    #[test]
    fn rule_does_not_fire_for_other_target_status() {
        let rule = rule_require(
            "reviewer-required",
            "in-progress",
            Condition {
                present: Some(true),
                ..cond("reviewer")
            },
        );
        // Transition to a *different* status -> rule never fires.
        let fields = fields_of(&[]);
        let out = evaluate_rules(&fields, &status_to("done"), &[rule]);
        assert!(out.is_empty());
    }

    #[test]
    fn field_set_does_not_trigger_transition_rules() {
        let rule = rule_require(
            "reviewer-required",
            "in-progress",
            Condition {
                present: Some(true),
                ..cond("reviewer")
            },
        );
        let change = ProposedChange::FieldSet {
            name: "status".to_string(),
            value: json!("in-progress"),
        };
        let fields = fields_of(&[]);
        let out = evaluate_rules(&fields, &change, &[rule]);
        assert!(
            out.is_empty(),
            "FieldSet must not trigger on_transition_to rules"
        );
    }

    #[test]
    fn one_of_is_case_insensitive_for_strings() {
        let rule = rule_require(
            "reviewer-allowlist",
            "in-progress",
            Condition {
                one_of: Some(vec![
                    toml::Value::String("Alice".to_string()),
                    toml::Value::String("Bob".to_string()),
                ]),
                ..cond("reviewer")
            },
        );
        // Stored as lowercase; allowlist uses different casing -> must still match.
        let fields = fields_of(&[("reviewer", json!("alice"))]);
        let out = evaluate_rules(&fields, &status_to("in-progress"), &[rule]);
        assert!(out.is_empty(), "case-insensitive membership should hold");
    }

    #[test]
    fn one_of_miss_produces_violation() {
        let rule = rule_require(
            "reviewer-allowlist",
            "in-progress",
            Condition {
                one_of: Some(vec![toml::Value::String("alice".to_string())]),
                ..cond("reviewer")
            },
        );
        let fields = fields_of(&[("reviewer", json!("carol"))]);
        let out = evaluate_rules(&fields, &status_to("in-progress"), &[rule]);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn require_all_is_logical_and() {
        let rule = WorkflowRule {
            code: "tested-before-merge".to_string(),
            on_transition_to: "done".to_string(),
            require: None,
            require_all: Some(vec![
                Condition {
                    eq: Some(toml::Value::Boolean(true)),
                    ..cond("tested")
                },
                Condition {
                    present: Some(true),
                    ..cond("reviewer")
                },
            ]),
            forbid_if: None,
            message: "must be tested and reviewed".to_string(),
            severity: Severity::Error,
        };

        // Both hold -> no violation.
        let ok = fields_of(&[("tested", json!(true)), ("reviewer", json!("alice"))]);
        assert!(evaluate_rules(&ok, &status_to("done"), std::slice::from_ref(&rule)).is_empty());

        // One missing -> violation.
        let partial = fields_of(&[("tested", json!(true))]);
        assert_eq!(
            evaluate_rules(&partial, &status_to("done"), &[rule]).len(),
            1
        );
    }

    #[test]
    fn forbid_if_blocks_when_condition_holds() {
        let rule = WorkflowRule {
            code: "no-cancel-after-merge".to_string(),
            on_transition_to: "cancelled".to_string(),
            require: None,
            require_all: None,
            forbid_if: Some(Condition {
                present: Some(true),
                ..cond("merged_at")
            }),
            message: "merged work cannot be cancelled".to_string(),
            severity: Severity::Error,
        };

        // merged_at present -> forbidden -> violation.
        let merged = fields_of(&[("merged_at", json!("2026-01-01"))]);
        assert_eq!(
            evaluate_rules(
                &merged,
                &status_to("cancelled"),
                std::slice::from_ref(&rule)
            )
            .len(),
            1
        );

        // merged_at absent -> allowed.
        let unmerged = fields_of(&[]);
        assert!(evaluate_rules(&unmerged, &status_to("cancelled"), &[rule]).is_empty());
    }

    #[test]
    fn returns_all_matching_violations_not_just_first() {
        let rules = vec![
            rule_require(
                "rule-a",
                "done",
                Condition {
                    present: Some(true),
                    ..cond("a")
                },
            ),
            rule_require(
                "rule-b",
                "done",
                Condition {
                    present: Some(true),
                    ..cond("b")
                },
            ),
            // Different target status -> should NOT fire.
            rule_require(
                "rule-c",
                "archived",
                Condition {
                    present: Some(true),
                    ..cond("c")
                },
            ),
        ];
        let fields = fields_of(&[]); // a, b both absent
        let out = evaluate_rules(&fields, &status_to("done"), &rules);
        let codes: Vec<&str> = out.iter().map(|v| v.code.as_str()).collect();
        assert_eq!(codes, vec!["rule-a", "rule-b"]);
    }

    #[test]
    fn unknown_field_is_treated_as_absent_no_panic() {
        // `eq` against a field that does not exist -> condition fails -> require
        // is violated, but importantly nothing panics.
        let rule = rule_require(
            "needs-x",
            "done",
            Condition {
                eq: Some(toml::Value::String("yes".to_string())),
                ..cond("nonexistent_field")
            },
        );
        let fields = fields_of(&[("something_else", json!(42))]);
        let out = evaluate_rules(&fields, &status_to("done"), &[rule]);
        assert_eq!(out.len(), 1, "absent field fails require -> one violation");
    }

    #[test]
    fn explicit_null_value_counts_as_absent() {
        let rule = rule_require(
            "reviewer-required",
            "in-progress",
            Condition {
                present: Some(true),
                ..cond("reviewer")
            },
        );
        let fields = fields_of(&[("reviewer", JsonValue::Null)]);
        let out = evaluate_rules(&fields, &status_to("in-progress"), &[rule]);
        assert_eq!(out.len(), 1, "explicit null is not present");
    }

    #[test]
    fn eq_matches_boolean_and_integer() {
        let bool_rule = rule_require(
            "tested",
            "done",
            Condition {
                eq: Some(toml::Value::Boolean(true)),
                ..cond("tested")
            },
        );
        let int_rule = rule_require(
            "level",
            "done",
            Condition {
                eq: Some(toml::Value::Integer(3)),
                ..cond("level")
            },
        );
        let fields = fields_of(&[("tested", json!(true)), ("level", json!(3))]);
        assert!(evaluate_rules(&fields, &status_to("done"), &[bool_rule]).is_empty());
        assert!(evaluate_rules(&fields, &status_to("done"), &[int_rule]).is_empty());
    }

    #[test]
    fn zero_violation_path_returns_empty_vec_without_allocation() {
        // An empty `Vec` does not allocate until first push; assert capacity 0
        // to document the zero-allocation guarantee on the clean path.
        let fields = fields_of(&[("reviewer", json!("alice"))]);
        let rule = rule_require(
            "reviewer-required",
            "in-progress",
            Condition {
                present: Some(true),
                ..cond("reviewer")
            },
        );
        let out = evaluate_rules(&fields, &status_to("in-progress"), &[rule]);
        assert!(out.is_empty());
        assert_eq!(
            out.capacity(),
            0,
            "no heap allocation on the zero-violation path"
        );
    }

    // =========================================================================
    // Automation evaluator tests (task-85)
    // =========================================================================

    use crate::config::{Action, Automation, Target, Trigger};
    use crate::db::Database;
    use crate::ticket::Ticket;
    use std::collections::BTreeMap as StdBTreeMap;
    use std::path::PathBuf;
    use tempfile::TempDir;

    // ── Test helpers ──────────────────────────────────────────────────────────

    fn open_temp_db(dir: &TempDir) -> Database {
        let db_path = dir.path().join(".ticketry").join("index.db");
        Database::open(&db_path).unwrap()
    }

    fn mk_ticket(id: &str, slug: &str, status: &str, branch: &str) -> Ticket {
        Ticket {
            id: id.to_string(),
            slug: slug.to_string(),
            status: status.to_string(),
            parent_id: None,
            is_milestone: false,
            title: "T".to_string(),
            assignee: None,
            labels: vec![],
            milestones: vec![],
            relations: StdBTreeMap::new(),
            depends_on: vec![],
            priority: None,
            acceptance_criteria: vec![],
            plan: None,
            notes: vec![],
            final_summary: None,
            references: vec![],
            ticket_type: None,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            extra: std::collections::HashMap::new(),
            path: PathBuf::from(format!("work/{slug}.task.md")),
            branch: branch.to_string(),
            description: String::new(),
        }
    }

    fn mk_ticket_with_parent(
        id: &str,
        slug: &str,
        status: &str,
        parent_id: &str,
        branch: &str,
    ) -> Ticket {
        let mut t = mk_ticket(id, slug, status, branch);
        t.parent_id = Some(parent_id.to_string());
        t
    }

    fn test_config() -> crate::Config {
        toml::from_str(
            r#"[statuses]
list = ["draft", "todo", "in-progress", "done", "blocked", "archived", "cancelled"]
default = "todo"
terminal = ["done", "archived", "cancelled"]
"#,
        )
        .expect("test config parses")
    }

    // ── trigger_matches ───────────────────────────────────────────────────────

    #[test]
    fn trigger_status_becomes_matches_correct_status() {
        let trigger = Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        };
        let ev = AutomationEvent::StatusBecame {
            new_status: "done".to_string(),
        };
        assert!(trigger_matches(&trigger, &ev));
    }

    #[test]
    fn trigger_status_becomes_no_match_on_different_status() {
        let trigger = Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        };
        let ev = AutomationEvent::StatusBecame {
            new_status: "in-progress".to_string(),
        };
        assert!(!trigger_matches(&trigger, &ev));
    }

    #[test]
    fn trigger_status_becomes_is_case_insensitive() {
        let trigger = Trigger::StatusBecomes {
            status_becomes: "Done".to_string(),
        };
        let ev = AutomationEvent::StatusBecame {
            new_status: "done".to_string(),
        };
        assert!(trigger_matches(&trigger, &ev));
    }

    #[test]
    fn trigger_field_becomes_matches_correct_field_and_value() {
        let trigger = Trigger::FieldBecomes {
            field: "priority".to_string(),
            becomes: toml::Value::String("high".to_string()),
        };
        let ev = AutomationEvent::FieldBecame {
            field: "priority".to_string(),
            new_value: toml::Value::String("high".to_string()),
        };
        assert!(trigger_matches(&trigger, &ev));
    }

    #[test]
    fn trigger_field_becomes_no_match_on_wrong_value() {
        let trigger = Trigger::FieldBecomes {
            field: "priority".to_string(),
            becomes: toml::Value::String("high".to_string()),
        };
        let ev = AutomationEvent::FieldBecame {
            field: "priority".to_string(),
            new_value: toml::Value::String("low".to_string()),
        };
        assert!(!trigger_matches(&trigger, &ev));
    }

    #[test]
    fn trigger_field_becomes_present_matches() {
        let trigger = Trigger::FieldBecomesPresent {
            field: "reviewer".to_string(),
            becomes_present: true,
        };
        let ev = AutomationEvent::FieldBecamePresent {
            field: "reviewer".to_string(),
        };
        assert!(trigger_matches(&trigger, &ev));
    }

    #[test]
    fn trigger_field_becomes_present_no_match_on_different_field() {
        let trigger = Trigger::FieldBecomesPresent {
            field: "reviewer".to_string(),
            becomes_present: true,
        };
        let ev = AutomationEvent::FieldBecamePresent {
            field: "assignee".to_string(),
        };
        assert!(!trigger_matches(&trigger, &ev));
    }

    #[test]
    fn trigger_cross_type_no_match() {
        // A StatusBecames trigger never matches a FieldBecame event.
        let trigger = Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        };
        let ev = AutomationEvent::FieldBecame {
            field: "status".to_string(),
            new_value: toml::Value::String("done".to_string()),
        };
        assert!(!trigger_matches(&trigger, &ev));
    }

    // ── condition filter ──────────────────────────────────────────────────────

    #[test]
    fn condition_filter_gates_automation_present_match() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        // Automation fires when status→done AND field "reviewed" is present.
        let automation = Automation {
            code: "close-if-reviewed".to_string(),
            enabled: true,
            when: Trigger::StatusBecomes {
                status_becomes: "done".to_string(),
            },
            condition: Some(Condition {
                field: Some("reviewed".to_string()),
                present: Some(true),
                ..Default::default()
            }),
            then: Action::SetStatus {
                on: Target::Current,
                relation: None,
                set_status: "archived".to_string(),
            },
        };

        let ticket_id = "aaaaaaaa-0000-0000-0000-000000000001";
        let t = mk_ticket(ticket_id, "task-1", "done", branch);
        db.upsert_ticket(&t).unwrap();

        let event = AutomationEvent::StatusBecame {
            new_status: "done".to_string(),
        };

        // Fields WITH "reviewed" → automation fires.
        let fields_with = fields_of(&[("reviewed", json!(true))]);
        let out = fire_automations(
            ticket_id,
            &fields_with,
            &event,
            std::slice::from_ref(&automation),
            &db,
            branch,
            0,
            &test_config(),
        )
        .unwrap();
        assert_eq!(out.len(), 1, "condition holds → effect emitted");
        assert_eq!(out[0].automation_code, "close-if-reviewed");

        // Fields WITHOUT "reviewed" → automation blocked.
        let fields_without = fields_of(&[]);
        let out2 = fire_automations(
            ticket_id,
            &fields_without,
            &event,
            &[automation],
            &db,
            branch,
            0,
            &test_config(),
        )
        .unwrap();
        assert!(out2.is_empty(), "condition fails → no effect");
    }

    // ── on = "parent" target resolution ──────────────────────────────────────

    #[test]
    fn target_parent_resolves_via_parent_id() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        let parent_id = "aaaaaaaa-0000-0000-0000-000000000010";
        let child_id = "aaaaaaaa-0000-0000-0000-000000000011";

        let parent = mk_ticket(parent_id, "task-1", "in-progress", branch);
        let child = mk_ticket_with_parent(child_id, "task-1.1", "done", parent_id, branch);

        db.upsert_ticket(&parent).unwrap();
        db.upsert_ticket(&child).unwrap();

        let automation = Automation {
            code: "close-parent".to_string(),
            enabled: true,
            when: Trigger::StatusBecomes {
                status_becomes: "done".to_string(),
            },
            condition: None,
            then: Action::SetStatus {
                on: Target::Parent,
                relation: None,
                set_status: "done".to_string(),
            },
        };

        let event = AutomationEvent::StatusBecame {
            new_status: "done".to_string(),
        };
        let fields = fields_of(&[("status", json!("done"))]);

        let out = fire_automations(
            child_id,
            &fields,
            &event,
            &[automation],
            &db,
            branch,
            0,
            &test_config(),
        )
        .unwrap();
        // Depth-1 cascade: closing the parent triggers the same automation on
        // the parent's parent (which doesn't exist), so no further effects.
        // The direct effect targets the parent.
        assert!(
            out.iter()
                .any(|e| e.target_id == parent_id && e.automation_code == "close-parent"),
            "effect on parent not found; effects = {:?}",
            out
        );
    }

    #[test]
    fn target_parent_empty_when_no_parent() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        let ticket_id = "aaaaaaaa-0000-0000-0000-000000000020";
        let t = mk_ticket(ticket_id, "task-2", "done", branch);
        db.upsert_ticket(&t).unwrap();

        let automation = Automation {
            code: "close-parent".to_string(),
            enabled: true,
            when: Trigger::StatusBecomes {
                status_becomes: "done".to_string(),
            },
            condition: None,
            then: Action::SetStatus {
                on: Target::Parent,
                relation: None,
                set_status: "done".to_string(),
            },
        };

        let event = AutomationEvent::StatusBecame {
            new_status: "done".to_string(),
        };
        let fields = fields_of(&[]);

        let out = fire_automations(
            ticket_id,
            &fields,
            &event,
            &[automation],
            &db,
            branch,
            0,
            &test_config(),
        )
        .unwrap();
        assert!(out.is_empty(), "no parent → no effects");
    }

    // ── on = "dependents" target resolution ──────────────────────────────────

    #[test]
    fn target_dependents_resolves_reverse_deps() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        let blocker_id = "aaaaaaaa-0000-0000-0000-000000000030";
        let dep1_id = "aaaaaaaa-0000-0000-0000-000000000031";
        let dep2_id = "aaaaaaaa-0000-0000-0000-000000000032";

        let blocker = mk_ticket(blocker_id, "task-3", "done", branch);
        let mut dep1 = mk_ticket(dep1_id, "task-3.1", "blocked", branch);
        dep1.depends_on = vec![blocker_id.to_string()];
        let mut dep2 = mk_ticket(dep2_id, "task-3.2", "blocked", branch);
        dep2.depends_on = vec![blocker_id.to_string()];

        db.upsert_ticket(&blocker).unwrap();
        db.upsert_ticket(&dep1).unwrap();
        db.upsert_ticket(&dep2).unwrap();

        let automation = Automation {
            code: "unblock-dependents".to_string(),
            enabled: true,
            when: Trigger::StatusBecomes {
                status_becomes: "done".to_string(),
            },
            condition: None,
            then: Action::SetStatus {
                on: Target::Dependents,
                relation: None,
                set_status: "todo".to_string(),
            },
        };

        let event = AutomationEvent::StatusBecame {
            new_status: "done".to_string(),
        };
        let fields = fields_of(&[]);

        let out = fire_automations(
            blocker_id,
            &fields,
            &event,
            &[automation],
            &db,
            branch,
            0,
            &test_config(),
        )
        .unwrap();

        // Direct effects: both dependents get set_status=todo.
        let direct: Vec<&AutomationEffect> = out
            .iter()
            .filter(|e| e.automation_code == "unblock-dependents")
            .collect();
        let target_ids: Vec<&str> = direct.iter().map(|e| e.target_id.as_str()).collect();
        assert!(target_ids.contains(&dep1_id), "dep1 should be unblocked");
        assert!(target_ids.contains(&dep2_id), "dep2 should be unblocked");
    }

    // ── on = "relation_sources" target resolution ─────────────────────────────

    #[test]
    fn target_relation_sources_resolves_via_db() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        let container_id = "aaaaaaaa-0000-0000-0000-000000000040";
        let member_id = "aaaaaaaa-0000-0000-0000-000000000041";

        let container = mk_ticket(container_id, "epic-1", "in-progress", branch);
        let mut member = mk_ticket(member_id, "task-4", "done", branch);
        // Insert relation: container -[contains]→ member.
        let mut relations = StdBTreeMap::new();
        relations.insert("contains".to_string(), vec![container_id.to_string()]);
        member.relations = relations;

        db.upsert_ticket(&container).unwrap();
        db.upsert_ticket(&member).unwrap();

        let automation = Automation {
            code: "close-container".to_string(),
            enabled: true,
            when: Trigger::StatusBecomes {
                status_becomes: "done".to_string(),
            },
            condition: None,
            then: Action::SetStatus {
                on: Target::RelationSources,
                relation: Some("contains".to_string()),
                set_status: "done".to_string(),
            },
        };

        let event = AutomationEvent::StatusBecame {
            new_status: "done".to_string(),
        };
        let fields = fields_of(&[]);

        let out = fire_automations(
            member_id,
            &fields,
            &event,
            &[automation],
            &db,
            branch,
            0,
            &test_config(),
        )
        .unwrap();

        let direct: Vec<&AutomationEffect> = out
            .iter()
            .filter(|e| e.automation_code == "close-container")
            .collect();
        assert!(
            direct.iter().any(|e| e.target_id == container_id),
            "container should be targeted; got: {:?}",
            direct
        );
    }

    // ── chain depth limit ─────────────────────────────────────────────────────

    #[test]
    fn chain_depth_limit_stops_at_three() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        // Build a linear chain: t0 → t1 → t2 → t3 → t4 (t0 has no parent).
        let ids: Vec<String> = (0..5)
            .map(|i| format!("aaaaaaaa-0000-0000-0000-{:012}", i))
            .collect();

        for (i, id) in ids.iter().enumerate() {
            let slug = format!("task-{i}");
            let mut t = mk_ticket(id, &slug, "done", branch);
            if i > 0 {
                t.parent_id = Some(ids[i - 1].clone());
            }
            db.upsert_ticket(&t).unwrap();
        }

        // Automation: when status→done, set parent status→done.
        let automation = Automation {
            code: "close-parent".to_string(),
            enabled: true,
            when: Trigger::StatusBecomes {
                status_becomes: "done".to_string(),
            },
            condition: None,
            then: Action::SetStatus {
                on: Target::Parent,
                relation: None,
                set_status: "done".to_string(),
            },
        };

        // Fire on t4 (deepest child): should cascade up to t3 (depth 1),
        // t2 (depth 2), t1 (depth 3).  t0 is depth 4 → suppressed.
        let event = AutomationEvent::StatusBecame {
            new_status: "done".to_string(),
        };
        let fields = fields_of(&[]);

        let out = fire_automations(
            &ids[4],
            &fields,
            &event,
            &[automation],
            &db,
            branch,
            0,
            &test_config(),
        )
        .unwrap();

        // Collect all targeted IDs.
        let targeted: Vec<&str> = out.iter().map(|e| e.target_id.as_str()).collect();

        // Depths 1-3: ids[3], ids[2], ids[1] should be targeted.
        assert!(
            targeted.contains(&ids[3].as_str()),
            "depth-1 target (ids[3]) missing"
        );
        assert!(
            targeted.contains(&ids[2].as_str()),
            "depth-2 target (ids[2]) missing"
        );
        assert!(
            targeted.contains(&ids[1].as_str()),
            "depth-3 target (ids[1]) missing"
        );

        // Depth 4: ids[0] must NOT be targeted (beyond CHAIN_DEPTH_LIMIT).
        assert!(
            !targeted.contains(&ids[0].as_str()),
            "depth-4 target (ids[0]) should be suppressed by chain limit"
        );
    }

    #[test]
    fn auto_close_parent_waits_for_all_siblings() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        let parent_id = "aaaaaaaa-0000-0000-0000-000000000050";
        let child1_id = "aaaaaaaa-0000-0000-0000-000000000051";
        let child2_id = "aaaaaaaa-0000-0000-0000-000000000052";

        let parent = mk_ticket(parent_id, "task-5", "todo", branch);
        let child1 = mk_ticket_with_parent(child1_id, "task-5.1", "done", parent_id, branch);
        let child2 = mk_ticket_with_parent(child2_id, "task-5.2", "todo", parent_id, branch);

        db.upsert_ticket(&parent).unwrap();
        db.upsert_ticket(&child1).unwrap();
        db.upsert_ticket(&child2).unwrap();

        let automation = Automation {
            code: "auto-close-parent".to_string(),
            enabled: true,
            when: Trigger::StatusBecomes {
                status_becomes: "done".to_string(),
            },
            condition: None,
            then: Action::SetStatus {
                on: Target::Parent,
                relation: None,
                set_status: "done".to_string(),
            },
        };

        let event = AutomationEvent::StatusBecame {
            new_status: "done".to_string(),
        };
        let fields = fields_of(&[("status", json!("done"))]);

        let out = fire_automations(
            child1_id,
            &fields,
            &event,
            &[automation],
            &db,
            branch,
            0,
            &test_config(),
        )
        .unwrap();
        assert!(
            out.is_empty(),
            "parent must not close until all siblings are done; got {:?}",
            out
        );
    }

    #[test]
    fn disabled_automation_is_skipped() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";

        let ticket_id = "aaaaaaaa-0000-0000-0000-000000000060";
        let t = mk_ticket(ticket_id, "task-6", "done", branch);
        db.upsert_ticket(&t).unwrap();

        let automation = Automation {
            code: "auto-close-parent".to_string(),
            enabled: false,
            when: Trigger::StatusBecomes {
                status_becomes: "done".to_string(),
            },
            condition: None,
            then: Action::SetStatus {
                on: Target::Current,
                relation: None,
                set_status: "archived".to_string(),
            },
        };

        let event = AutomationEvent::StatusBecame {
            new_status: "done".to_string(),
        };
        let out = fire_automations(
            ticket_id,
            &fields_of(&[]),
            &event,
            &[automation],
            &db,
            branch,
            0,
            &test_config(),
        )
        .unwrap();
        assert!(out.is_empty(), "disabled automation must not fire");
    }

    #[test]
    fn no_automations_returns_empty() {
        let dir = TempDir::new().unwrap();
        let db = open_temp_db(&dir);
        let branch = "main";
        let ticket_id = "aaaaaaaa-0000-0000-0000-000000000099";
        let t = mk_ticket(ticket_id, "task-99", "done", branch);
        db.upsert_ticket(&t).unwrap();

        let event = AutomationEvent::StatusBecame {
            new_status: "done".to_string(),
        };
        let out = fire_automations(
            ticket_id,
            &fields_of(&[]),
            &event,
            &[],
            &db,
            branch,
            0,
            &test_config(),
        )
        .unwrap();
        assert!(out.is_empty());
    }
}
