use std::path::Path;

use crate::config::Config;

use super::includes::INSTRUCTIONS_DIR;
use super::{render_agents_section, SECTION_END, SECTION_START};

/// Extract the generated section body from `content` (text between sentinel markers).
///
/// Returns `None` when either marker is missing or `end` appears before `start`.
pub fn extract_section_body(content: &str) -> Option<String> {
    let start_idx = content.find(SECTION_START)?;
    let after_start = start_idx + SECTION_START.len();
    let body_start = if content[after_start..].starts_with('\n') {
        after_start + 1
    } else {
        after_start
    };
    let end_rel = content[body_start..].find(SECTION_END)?;
    let body = &content[body_start..body_start + end_rel];
    Some(body.trim_end().to_string())
}

/// Whether `rel_path` is a fully-owned standalone instruction module
/// (whole file is generated content — no surrounding prose, no markers).
pub fn is_standalone_module_path(rel_path: &str) -> bool {
    let normalized = rel_path.replace('\\', "/");
    normalized.starts_with(&format!("{INSTRUCTIONS_DIR}/")) && normalized.ends_with(".md")
}

/// The module id a standalone `.instructions/<id>.md` path refers to.
pub fn module_id_from_rel(rel_path: &str) -> Option<String> {
    let normalized = rel_path.replace('\\', "/");
    let name = normalized.strip_prefix(&format!("{INSTRUCTIONS_DIR}/"))?;
    name.strip_suffix(".md").map(str::to_string)
}

/// Compare agent instruction content in `candidate_files` against the current config.
///
/// Returns paths (relative to `repo_root`) whose committed content differs from
/// freshly rendered output.
///
/// - Standalone modules under `.instructions/` are compared as whole files.
/// - Other files are only checked when they contain legacy sentinel markers;
///   files without markers are skipped (not installed).
pub fn find_stale_agent_sections(
    repo_root: &Path,
    config: &Config,
    candidate_files: &[&str],
) -> Vec<String> {
    let current = render_agents_section(config, Some(repo_root));
    let current_body = current.trim_end();

    let mut stale = Vec::new();
    for name in candidate_files {
        let path = repo_root.join(name);
        if !path.is_file() {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };

        if is_standalone_module_path(name) {
            // Each standalone module renders from its own template: comparing
            // the product manual against the config section would report it
            // permanently stale.
            let expected = match module_id_from_rel(name) {
                Some(id) => super::render_module(&id, config, Some(repo_root)),
                None => current.clone(),
            };
            if content.trim_end() != expected.trim_end() {
                stale.push(name.to_string());
            }
            continue;
        }

        if !content.contains(SECTION_START) {
            continue;
        }
        let Some(committed) = extract_section_body(&content) else {
            continue;
        };
        if committed != current_body {
            stale.push(name.to_string());
        }
    }
    stale
}

/// Insert or replace the `ticketry:agents` section inside `existing_file_content`.
///
/// If the sentinel markers are found, the content between them (inclusive) is
/// replaced. Otherwise the section is appended at the end of the file.
///
/// The section is always wrapped with the sentinel markers so subsequent calls
/// are idempotent.
///
/// Prefer [`super::install_module`] for new installs (standalone file + include).
pub fn upsert_section(existing_file_content: &str, section_body: &str) -> String {
    let wrapped = format!(
        "{}\n{}\n{}",
        SECTION_START,
        section_body.trim_end(),
        SECTION_END
    );

    if let (Some(start), Some(end)) = (
        existing_file_content.find(SECTION_START),
        existing_file_content.find(SECTION_END),
    ) {
        let end_of_marker = end + SECTION_END.len();
        let mut result = String::with_capacity(existing_file_content.len() + wrapped.len());
        result.push_str(&existing_file_content[..start]);
        result.push_str(&wrapped);
        result.push_str(&existing_file_content[end_of_marker..]);
        result
    } else {
        // Append: ensure a trailing newline before the section.
        let mut result = existing_file_content.to_string();
        if !result.is_empty() && !result.ends_with('\n') {
            result.push('\n');
        }
        if !result.is_empty() && !result.ends_with("\n\n") {
            result.push('\n');
        }
        result.push_str(&wrapped);
        result.push('\n');
        result
    }
}
