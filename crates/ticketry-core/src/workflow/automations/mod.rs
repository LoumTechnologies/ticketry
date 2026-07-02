use crate::config::{Action, Automation, Condition, Target, Trigger};
use crate::db::Database;
use crate::error::Result;
use serde_json::{json, Value as JsonValue};

use super::{rules::condition_holds, ticket_to_fields, TicketFields};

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
    /// Cascade depth from the original mutation (0 = direct effect, 1+ = chained).
    pub depth: u8,
}

/// Human-readable summary of an automation action for CLI output.
pub fn format_action_display(action: &Action) -> String {
    match action {
        Action::SetStatus { set_status, .. } => set_status.clone(),
        Action::SetField {
            set_field, value, ..
        } => {
            format!("{set_field}={}", format_toml_value(value))
        }
    }
}

fn format_toml_value(value: &toml::Value) -> String {
    match value {
        toml::Value::String(s) => s.clone(),
        toml::Value::Boolean(b) => b.to_string(),
        toml::Value::Integer(i) => i.to_string(),
        toml::Value::Float(f) => f.to_string(),
        other => other.to_string(),
    }
}

/// Build the `automations_applied` array for MCP mutation responses.
pub fn automations_applied_to_json(
    applied: &[AutomationEffect],
    db: &Database,
    branch: &str,
) -> Vec<JsonValue> {
    applied
        .iter()
        .filter_map(|effect| {
            let target = db.get_ticket(&effect.target_id, branch).ok()?;
            Some(json!({
                "target": target.slug,
                "action": format_action_display(&effect.action),
                "code": effect.automation_code,
            }))
        })
        .collect()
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
                depth,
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

#[cfg(test)]
mod tests;
