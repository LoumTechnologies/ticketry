//! Manage standalone instruction modules under `.instructions/` and
//! `@.instructions/<id>.md` include lines in AGENTS.md / CLAUDE.md.
//!
//! This replaces the old pattern of embedding marked sections into root agent
//! files. See agent-toolbox `instructions/README.md` for the method.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::Result;

/// Directory name for per-repo instruction module copies.
pub const INSTRUCTIONS_DIR: &str = ".instructions";

/// Product manual module id (written by `ticketry init`).
pub const PRODUCT_MODULE_ID: &str = "ticketry";

/// Config-derived module id (ticket types, workflow rules, automations).
pub const CONFIG_MODULE_ID: &str = "ticketry-config";

/// Preferred CLAUDE.md pointer so Claude loads AGENTS.md + nested includes.
pub const AGENTS_POINTER: &str = "@AGENTS.md";

/// Root files that may receive include lines.
pub const INCLUDE_TARGETS: &[&str] = &["AGENTS.md", "CLAUDE.md"];

/// Legacy product-manual heading embedded in AGENTS.md by older init versions.
pub const LEGACY_PRODUCT_HEADING: &str = "## Ticketry — ticket management";

/// Legacy product-manual end sentinel.
pub const LEGACY_PRODUCT_END: &str = "[//]: # (END TICKETRY DESCRIPTION)";

/// Claude Code / multi-agent import line for a module id.
pub fn include_line(id: &str) -> String {
    format!("@{INSTRUCTIONS_DIR}/{id}.md")
}

/// Repo-relative path of a module file.
pub fn module_rel_path(id: &str) -> String {
    format!("{INSTRUCTIONS_DIR}/{id}.md")
}

/// Absolute path of a module file under `repo_root`.
pub fn module_path(repo_root: &Path, id: &str) -> PathBuf {
    repo_root.join(INSTRUCTIONS_DIR).join(format!("{id}.md"))
}

/// Default path for the config-derived agents module.
pub fn config_module_path(repo_root: &Path) -> PathBuf {
    module_path(repo_root, CONFIG_MODULE_ID)
}

/// Default path for the product manual module.
pub fn product_module_path(repo_root: &Path) -> PathBuf {
    module_path(repo_root, PRODUCT_MODULE_ID)
}

/// True when the file has a line that is exactly `@AGENTS.md`.
pub fn has_agents_pointer(file: &Path) -> bool {
    fs::read_to_string(file)
        .map(|c| c.lines().any(|l| l.trim() == AGENTS_POINTER))
        .unwrap_or(false)
}

/// Whether `file` currently contains the include line for `id`.
pub fn has_include(file: &Path, id: &str) -> bool {
    let line = include_line(id);
    fs::read_to_string(file)
        .map(|c| c.lines().any(|l| l.trim() == line))
        .unwrap_or(false)
}

/// Whether `file_name` is considered to include module `id`.
///
/// For `CLAUDE.md`, a bare `@AGENTS.md` pointer counts as covered when
/// `AGENTS.md` itself has the module include (avoids double-loading in Claude).
pub fn effectively_includes(repo: &Path, file_name: &str, id: &str) -> bool {
    let file = repo.join(file_name);
    if has_include(&file, id) {
        return true;
    }
    if file_name == "CLAUDE.md" && has_agents_pointer(&file) {
        return has_include(&repo.join("AGENTS.md"), id);
    }
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncludeChange {
    Appended,
    Created,
    Removed,
    AlreadyPresent,
    Missing,
}

/// Append an include line at the end of `file` if not already present.
/// Creates the file when missing.
pub fn ensure_include(file: &Path, id: &str) -> Result<IncludeChange> {
    let line = include_line(id);
    if file.is_file() {
        let content = fs::read_to_string(file)?;
        if content.lines().any(|l| l.trim() == line) {
            return Ok(IncludeChange::AlreadyPresent);
        }
        let mut new_content = content;
        if !new_content.is_empty() && !new_content.ends_with('\n') {
            new_content.push('\n');
        }
        // Blank line before the first @.instructions/ include when the file has body text.
        let already_has_instr_include = new_content
            .lines()
            .any(|l| l.trim().starts_with(&format!("@{INSTRUCTIONS_DIR}/")));
        if !new_content.is_empty() && !already_has_instr_include && !new_content.ends_with("\n\n") {
            new_content.push('\n');
        }
        new_content.push_str(&line);
        new_content.push('\n');
        fs::write(file, new_content)?;
        Ok(IncludeChange::Appended)
    } else {
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(file, format!("{line}\n"))?;
        Ok(IncludeChange::Created)
    }
}

/// Remove the include line for `id` from `file` if present.
pub fn remove_include(file: &Path, id: &str) -> Result<IncludeChange> {
    let line = include_line(id);
    if !file.is_file() {
        return Ok(IncludeChange::Missing);
    }
    let content = fs::read_to_string(file)?;
    let mut changed = false;
    let mut out_lines: Vec<&str> = Vec::new();
    for l in content.lines() {
        if l.trim() == line {
            changed = true;
            continue;
        }
        out_lines.push(l);
    }
    if !changed {
        return Ok(IncludeChange::AlreadyPresent);
    }
    let mut new_content = out_lines.join("\n");
    if !new_content.is_empty() {
        new_content.push('\n');
    }
    while new_content.ends_with("\n\n\n") {
        new_content.pop();
    }
    fs::write(file, new_content)?;
    Ok(IncludeChange::Removed)
}

/// Ensure CLAUDE.md prefers a bare `@AGENTS.md` pointer.
///
/// - Creates CLAUDE.md with `@AGENTS.md` when missing.
/// - Appends `@AGENTS.md` when the file exists without it.
/// - When the pointer is present, strips direct `@.instructions/*` lines so
///   Claude does not double-load modules already included from AGENTS.md.
pub fn ensure_claude_agents_pointer(repo: &Path) -> Result<IncludeChange> {
    let claude = repo.join("CLAUDE.md");
    if !claude.is_file() {
        fs::write(&claude, format!("{AGENTS_POINTER}\n"))?;
        return Ok(IncludeChange::Created);
    }

    let content = fs::read_to_string(&claude)?;
    let has_pointer = content.lines().any(|l| l.trim() == AGENTS_POINTER);

    if has_pointer {
        // Strip direct module includes that would double-load under Claude.
        let mut changed = false;
        let mut out_lines: Vec<&str> = Vec::new();
        for l in content.lines() {
            let trimmed = l.trim();
            if trimmed.starts_with(&format!("@{INSTRUCTIONS_DIR}/")) {
                changed = true;
                continue;
            }
            out_lines.push(l);
        }
        if changed {
            let mut new_content = out_lines.join("\n");
            if !new_content.is_empty() {
                new_content.push('\n');
            }
            fs::write(&claude, new_content)?;
        }
        return Ok(if changed {
            IncludeChange::Removed
        } else {
            IncludeChange::AlreadyPresent
        });
    }

    let mut new_content = content;
    if !new_content.is_empty() && !new_content.ends_with('\n') {
        new_content.push('\n');
    }
    if !new_content.is_empty() && !new_content.ends_with("\n\n") {
        new_content.push('\n');
    }
    new_content.push_str(AGENTS_POINTER);
    new_content.push('\n');
    fs::write(&claude, new_content)?;
    Ok(IncludeChange::Appended)
}

/// Write (or rewrite) a standalone instruction module and ensure includes.
///
/// - Body is written byte-for-byte to `.instructions/<id>.md` (idempotent rewrite).
/// - `@.instructions/<id>.md` is appended to AGENTS.md if missing.
/// - CLAUDE.md is steered toward `@AGENTS.md` (no direct module include when the pointer is present).
pub fn install_module(repo: &Path, id: &str, body: &str) -> Result<ModuleInstallReport> {
    let dest_dir = repo.join(INSTRUCTIONS_DIR);
    fs::create_dir_all(&dest_dir)?;

    let dest = module_path(repo, id);
    let mut body = body.trim_end().to_string();
    body.push('\n');
    fs::write(&dest, &body)?;

    let agents = repo.join("AGENTS.md");
    let agents_change = ensure_include(&agents, id)?;

    let claude_change = ensure_claude_agents_pointer(repo)?;
    // Prefer @AGENTS.md; never also write a direct module include on CLAUDE.md.
    let claude = repo.join("CLAUDE.md");
    if !has_agents_pointer(&claude) {
        let _ = ensure_include(&claude, id)?;
    } else {
        let _ = remove_include(&claude, id)?;
    }

    Ok(ModuleInstallReport {
        path: dest,
        agents_change,
        claude_change,
    })
}

#[derive(Debug)]
pub struct ModuleInstallReport {
    pub path: PathBuf,
    pub agents_change: IncludeChange,
    pub claude_change: IncludeChange,
}

/// Remove a legacy product-manual block (heading … END TICKETRY DESCRIPTION) from content.
///
/// Returns the cleaned content and whether a block was removed.
pub fn strip_legacy_product_section(content: &str) -> (String, bool) {
    if let Some(start) = content.find(LEGACY_PRODUCT_HEADING) {
        let after_start = start + LEGACY_PRODUCT_HEADING.len();
        let end = content[after_start..]
            .find(LEGACY_PRODUCT_END)
            .map(|i| after_start + i + LEGACY_PRODUCT_END.len())
            .unwrap_or(content.len());
        let mut out = String::with_capacity(content.len());
        out.push_str(&content[..start]);
        out.push_str(&content[end..]);
        // Collapse runs of 3+ newlines left by the removal.
        while out.contains("\n\n\n\n") {
            out = out.replace("\n\n\n\n", "\n\n\n");
        }
        return (out, true);
    }
    (content.to_string(), false)
}

/// Remove a legacy `<!-- ticketry:agents:start -->` … `end` block from content.
pub fn strip_legacy_config_section(
    content: &str,
    start_marker: &str,
    end_marker: &str,
) -> (String, bool) {
    if let (Some(start), Some(end)) = (content.find(start_marker), content.find(end_marker)) {
        if end < start {
            return (content.to_string(), false);
        }
        let end_of_marker = end + end_marker.len();
        let mut out = String::with_capacity(content.len());
        out.push_str(&content[..start]);
        out.push_str(&content[end_of_marker..]);
        while out.contains("\n\n\n\n") {
            out = out.replace("\n\n\n\n", "\n\n\n");
        }
        return (out, true);
    }
    (content.to_string(), false)
}

/// Strip known legacy embedded ticketry sections from AGENTS.md (and similar).
///
/// Writes the file back only when something was removed.
pub fn migrate_legacy_root_sections(repo: &Path, file_name: &str) -> Result<bool> {
    use super::{SECTION_END, SECTION_START};

    let path = repo.join(file_name);
    if !path.is_file() {
        return Ok(false);
    }
    let content = fs::read_to_string(&path)?;
    let (after_product, p) = strip_legacy_product_section(&content);
    let (after_config, c) = strip_legacy_config_section(&after_product, SECTION_START, SECTION_END);
    if !(p || c) {
        return Ok(false);
    }
    let mut cleaned = after_config;
    // Trim leading blank lines if the file now starts empty.
    while cleaned.starts_with('\n') {
        cleaned.remove(0);
    }
    fs::write(&path, &cleaned)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp_repo(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ticketry-includes-{}-{}-{}",
            label,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn include_line_format() {
        assert_eq!(include_line("ticketry"), "@.instructions/ticketry.md");
        assert_eq!(
            include_line("ticketry-config"),
            "@.instructions/ticketry-config.md"
        );
    }

    #[test]
    fn install_module_writes_file_and_include() {
        let repo = tmp_repo("install");
        let report = install_module(&repo, "ticketry", "# Ticketry\n\nHello.\n").unwrap();
        assert!(report.path.is_file());
        assert_eq!(
            fs::read_to_string(&report.path).unwrap(),
            "# Ticketry\n\nHello.\n"
        );
        let agents = fs::read_to_string(repo.join("AGENTS.md")).unwrap();
        assert!(agents.contains("@.instructions/ticketry.md"));
        let claude = fs::read_to_string(repo.join("CLAUDE.md")).unwrap();
        assert!(claude.lines().any(|l| l.trim() == "@AGENTS.md"));
        assert!(!claude.contains("@.instructions/ticketry.md"));
        let _ = fs::remove_dir_all(&repo);
    }

    #[test]
    fn strip_legacy_product_preserves_other_content() {
        let content = format!(
            "{heading}\n\nbody\n\n{end}\n\n<!-- EXEDOCS -->\nkeep me\n",
            heading = LEGACY_PRODUCT_HEADING,
            end = LEGACY_PRODUCT_END
        );
        let (out, removed) = strip_legacy_product_section(&content);
        assert!(removed);
        assert!(!out.contains("body"));
        assert!(out.contains("<!-- EXEDOCS -->"));
        assert!(out.contains("keep me"));
    }

    #[test]
    fn ensure_include_is_idempotent() {
        let repo = tmp_repo("idempotent");
        let agents = repo.join("AGENTS.md");
        fs::write(&agents, "# Project\n\nNotes.\n").unwrap();
        assert_eq!(
            ensure_include(&agents, "ticketry").unwrap(),
            IncludeChange::Appended
        );
        assert_eq!(
            ensure_include(&agents, "ticketry").unwrap(),
            IncludeChange::AlreadyPresent
        );
        let c = fs::read_to_string(&agents).unwrap();
        assert_eq!(c.matches("@.instructions/ticketry.md").count(), 1);
        let _ = fs::remove_dir_all(&repo);
    }
}
