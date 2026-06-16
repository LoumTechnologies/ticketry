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

mod automations;
mod rules;

pub use automations::{
    apply_automation_effect, apply_automation_effects, fire_automations,
    run_automations_after_mutation, AutomationEffect, AutomationEvent,
};
pub use rules::{evaluate_rules, ProposedChange, RuleViolation, TicketFields};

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
