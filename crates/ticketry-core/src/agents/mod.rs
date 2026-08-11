//! Render a deterministic Markdown section describing the repo's configured
//! ticket types, field schemas, hierarchy rules, and relations.
//!
//! The output is byte-for-byte stable across invocations for the same config:
//! types are sorted by name, fields by name, relations by name.
//! No timestamps or runtime nondeterminism is included.
//!
//! Project generators install this content as a **standalone module** under
//! `.instructions/` with a single `@.instructions/<id>.md` include line in
//! `AGENTS.md` (see [`includes`]), not as a marked slice of the root file.

use std::path::Path;

use crate::config::{Config, TicketTypeConfig};
mod includes;
mod render;
mod section;

use render::{render_automation, render_rule, render_type};

#[cfg(test)]
mod tests;

pub use includes::{
    config_module_path, effectively_includes, ensure_claude_agents_pointer, ensure_include,
    has_include, include_line, install_module, migrate_legacy_root_sections, module_path,
    module_rel_path, product_module_path, remove_include, strip_legacy_config_section,
    strip_legacy_product_section, IncludeChange, ModuleInstallReport, AGENTS_POINTER,
    CONFIG_MODULE_ID, INCLUDE_TARGETS, INSTRUCTIONS_DIR, LEGACY_PRODUCT_END,
    LEGACY_PRODUCT_HEADING, PRODUCT_MODULE_ID,
};
pub use section::{
    extract_section_body, find_stale_agent_sections, is_standalone_module_path, module_id_from_rel,
    upsert_section,
};

/// Sentinel markers used to delimit a generated section when embedding into a
/// mixed file (legacy). Prefer [`install_module`] for new installs.
pub const SECTION_START: &str = "<!-- ticketry:agents:start -->";
pub const SECTION_END: &str = "<!-- ticketry:agents:end -->";

/// Render the product manual installed at `.instructions/ticketry.md`.
///
/// This is generated content — never hand-edit the installed file, because
/// `ticketry init` and `ticketry agents --output .instructions/ticketry.md`
/// both rewrite it wholesale. Edit `product_template.md` instead.
///
/// Lives in core (rather than the CLI) so `init`, `agents`, and the staleness
/// check all render from one source; when it lived in the CLI, `agents` had no
/// way to reach it and wrote the *config* body into this module instead.
pub fn render_product_module(config: &Config) -> String {
    include_str!("product_template.md")
        .replace("{{statuses}}", &config.statuses.list.join(", "))
        .replace("{{default_status}}", &config.statuses.default)
        .replace("{{id_prefix}}", &config.ticket.id_prefix)
        .replace("{{ms_prefix}}", &config.ticket.milestone_prefix)
        .replace("{{default_location}}", &config.ticket.default_location)
}

/// Render whichever module `id` names, so callers that resolve an id from a
/// path get the matching body rather than always getting the config section.
pub fn render_module(id: &str, config: &Config, repo_root: Option<&Path>) -> String {
    if id == PRODUCT_MODULE_ID {
        render_product_module(config)
    } else {
        render_agents_section(config, repo_root)
    }
}

/// Default files checked by `ticketry agents --check`.
///
/// The primary path is the standalone config module. Legacy root files are
/// still scanned so existing marker-based installs keep warning until migrated.
pub const DEFAULT_CHECK_FILES: &[&str] = &[
    ".instructions/ticketry.md",
    ".instructions/ticketry-config.md",
    "AGENTS.md",
    "WORKFLOW.md",
];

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
