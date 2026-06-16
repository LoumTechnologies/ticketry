//! Render a deterministic Markdown section describing the repo's configured
//! ticket types, field schemas, hierarchy rules, and relations.
//!
//! The output is byte-for-byte stable across invocations for the same config:
//! types are sorted by name, fields by name, relations by name.
//! No timestamps or runtime nondeterminism is included.

use std::path::Path;

use crate::config::{Config, TicketTypeConfig};
mod render;
mod section;

use render::{render_automation, render_rule, render_type};

#[cfg(test)]
mod tests;

pub use section::{extract_section_body, find_stale_agent_sections, upsert_section};

/// Sentinel markers used to delimit the generated section in a file.
pub const SECTION_START: &str = "<!-- ticketry:agents:start -->";
pub const SECTION_END: &str = "<!-- ticketry:agents:end -->";

/// Default files checked by `ticketry agents --check`.
pub const DEFAULT_CHECK_FILES: &[&str] = &["AGENTS.md", "WORKFLOW.md"];

/// Render the full Markdown section for the given `config`.
///
/// When no `[[ticket_types]]` are configured, returns a short note describing
/// the default single-`task`-type behavior. Otherwise, returns one subsection
/// per configured type, sorted alphabetically by name.
///
/// Also includes sections for workflow rules and automations (sorted by code).
pub fn render_agents_section(config: &Config, repo_root: Option<&Path>) -> String {
    let mut out = String::new();

    out.push_str("## Ticket Types\n\n");

    if config.ticket_types.is_empty() {
        out.push_str(
            "No `[[ticket_types]]` are configured in `.ticketry.toml`. \
             Ticketry uses a single implicit ticket type (`task`) with the \
             prefix `",
        );
        out.push_str(&config.ticket.id_prefix);
        out.push_str(
            "`. All tickets share the same field schema (no per-type \
             restrictions). To define custom types with hierarchy rules, \
             relations, and field schemas, add `[[ticket_types]]` entries to \
             `.ticketry.toml`.\n",
        );
    } else {
        let mut types: Vec<&TicketTypeConfig> = config.ticket_types.iter().collect();
        types.sort_by(|a, b| a.name.cmp(&b.name));

        for tt in types {
            render_type(&mut out, tt, repo_root);
        }
    }

    // Add workflow rules section
    out.push_str("\n## Workflow Rules\n\n");
    if config.workflow.rules.is_empty() {
        out.push_str("No workflow rules are configured.\n");
    } else {
        let mut rules = config.workflow.rules.clone();
        rules.sort_by(|a, b| a.code.cmp(&b.code));
        for rule in rules {
            render_rule(&mut out, &rule);
        }
    }

    // Add automations section
    out.push_str("\n## Automations\n\n");
    if config.workflow.automations.is_empty() {
        out.push_str("No automations are configured.\n");
    } else {
        let mut automations = config.workflow.automations.clone();
        automations.sort_by(|a, b| a.code.cmp(&b.code));
        for automation in automations {
            render_automation(&mut out, &automation);
        }
    }

    out
}
