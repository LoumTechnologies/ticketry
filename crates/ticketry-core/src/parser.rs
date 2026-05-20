use chrono::Utc;
use std::path::{Path, PathBuf};

use crate::{
    config::Config,
    error::{Error, Result},
    ticket::{AcItem, Frontmatter, Ticket},
};

/// Fields that are strictly derived from the file path and must not appear in frontmatter.
const PATH_DERIVED_FIELDS: &[&str] = &["id", "status", "parent_id", "is_milestone"];

// ── Public entry points ──────────────────────────────────────────────────────

pub fn parse_ticket_file(
    path: &Path,
    work_dir: &Path,
    branch: &str,
    config: &Config,
) -> Result<Ticket> {
    let content = std::fs::read_to_string(path)?;
    parse_ticket_content(&content, path, work_dir, branch, config)
}

pub fn parse_ticket_content(
    content: &str,
    path: &Path,
    work_dir: &Path,
    branch: &str,
    config: &Config,
) -> Result<Ticket> {
    validate_no_path_fields(content)?;

    let id = derive_id(path)?;
    let status = derive_status(path, work_dir, config)?;
    let is_milestone = id.starts_with(&format!("{}-", config.ticket.milestone_prefix));
    let parent_id = if is_milestone { None } else { derive_parent_id(&id) };

    let (frontmatter, description) = split_frontmatter(content)?;

    Ok(Ticket {
        id,
        status,
        parent_id,
        is_milestone,
        path: path.to_path_buf(),
        branch: branch.to_string(),
        title: frontmatter.title,
        assignee: frontmatter.assignee,
        labels: frontmatter.labels,
        milestones: frontmatter.milestones,
        depends_on: frontmatter.depends_on,
        priority: frontmatter.priority,
        acceptance_criteria: frontmatter.acceptance_criteria,
        plan: frontmatter.plan,
        notes: frontmatter.notes,
        final_summary: frontmatter.final_summary,
        references: frontmatter.references,
        created_at: frontmatter.created_at,
        updated_at: frontmatter.updated_at,
        description,
    })
}

/// Render a ticket back to its on-disk markdown representation.
pub fn render_ticket(ticket: &Ticket) -> String {
    let fm = Frontmatter {
        title: ticket.title.clone(),
        assignee: ticket.assignee.clone(),
        labels: ticket.labels.clone(),
        milestones: ticket.milestones.clone(),
        depends_on: ticket.depends_on.clone(),
        priority: ticket.priority.clone(),
        acceptance_criteria: ticket.acceptance_criteria.clone(),
        plan: ticket.plan.clone(),
        notes: ticket.notes.clone(),
        final_summary: ticket.final_summary.clone(),
        references: ticket.references.clone(),
        created_at: ticket.created_at,
        updated_at: ticket.updated_at,
    };
    let yaml = serde_yaml::to_string(&fm).unwrap_or_default();
    if ticket.description.is_empty() {
        format!("---\n{yaml}---\n")
    } else {
        format!("---\n{yaml}---\n\n{}", ticket.description)
    }
}

/// Generate the initial markdown content for a new ticket.
/// `dod` items are pre-populated as unchecked acceptance-criteria.
pub fn new_ticket_content(
    title: &str,
    milestones: &[String],
    depends_on: &[String],
    dod: &[String],
) -> String {
    let now = Utc::now();
    let acceptance_criteria = dod
        .iter()
        .map(|t| AcItem { text: t.clone(), done: false })
        .collect();
    let fm = Frontmatter {
        title: title.to_string(),
        assignee: None,
        labels: vec![],
        milestones: milestones.to_vec(),
        depends_on: depends_on.to_vec(),
        priority: None,
        acceptance_criteria,
        plan: None,
        notes: vec![],
        final_summary: None,
        references: vec![],
        created_at: now,
        updated_at: now,
    };
    let yaml = serde_yaml::to_string(&fm).unwrap_or_default();
    format!("---\n{yaml}---\n\n")
}

/// Walk all status directories and return paths to every `.md` file.
pub fn scan_work_dir(work_dir: &Path, config: &Config) -> Result<Vec<PathBuf>> {
    let mut paths = vec![];
    for status in &config.statuses.list {
        let dir = work_dir.join(status);
        if dir.is_dir() {
            for entry in std::fs::read_dir(&dir)? {
                let path = entry?.path();
                if path.extension().and_then(|e| e.to_str()) == Some("md") {
                    paths.push(path);
                }
            }
        }
    }
    Ok(paths)
}

/// Compute the next available top-level ticket ID by scanning the work directory.
pub fn next_top_level_id(work_dir: &Path, config: &Config) -> Result<String> {
    let prefix = format!("{}-", config.ticket.id_prefix);
    let max = scan_work_dir(work_dir, config)?
        .into_iter()
        .filter_map(|p| {
            let stem = p.file_stem()?.to_str()?.to_string();
            let n_str = stem.strip_prefix(&prefix)?;
            if n_str.contains('.') {
                return None;
            }
            n_str.parse::<u32>().ok()
        })
        .max()
        .unwrap_or(0);
    Ok(format!("{}{}", prefix, max + 1))
}

/// Compute the next available child ID for a given parent.
pub fn next_child_id(parent_id: &str, work_dir: &Path, config: &Config) -> Result<String> {
    let child_prefix = format!("{}.", parent_id);
    let max = scan_work_dir(work_dir, config)?
        .into_iter()
        .filter_map(|p| {
            let stem = p.file_stem()?.to_str()?.to_string();
            let suffix = stem.strip_prefix(&child_prefix)?;
            if suffix.contains('.') {
                return None;
            }
            suffix.parse::<u32>().ok()
        })
        .max()
        .unwrap_or(0);
    Ok(format!("{}.{}", parent_id, max + 1))
}

/// Compute the next available milestone ID.
pub fn next_milestone_id(work_dir: &Path, config: &Config) -> Result<String> {
    let prefix = format!("{}-", config.ticket.milestone_prefix);
    let max = scan_work_dir(work_dir, config)?
        .into_iter()
        .filter_map(|p| {
            let stem = p.file_stem()?.to_str()?.to_string();
            let n_str = stem.strip_prefix(&prefix)?;
            n_str.parse::<u32>().ok()
        })
        .max()
        .unwrap_or(0);
    Ok(format!("{}{}", prefix, max + 1))
}

// ── Path field derivation ────────────────────────────────────────────────────

pub fn derive_id(path: &Path) -> Result<String> {
    path.file_stem()
        .and_then(|s| s.to_str())
        .map(str::to_string)
        .ok_or_else(|| Error::Parse(format!("Cannot derive ID from path: {}", path.display())))
}

pub fn derive_status(path: &Path, work_dir: &Path, config: &Config) -> Result<String> {
    let parent = path
        .parent()
        .ok_or_else(|| Error::Parse("Ticket file has no parent directory".into()))?;
    let status_dir = if parent.is_absolute() {
        parent
            .strip_prefix(work_dir)
            .map_err(|_| {
                Error::Parse(format!(
                    "Ticket {} is not inside work dir {}",
                    path.display(),
                    work_dir.display()
                ))
            })?
            .components()
            .next()
            .and_then(|c| c.as_os_str().to_str())
            .map(str::to_string)
    } else {
        parent
            .components()
            .next()
            .and_then(|c| c.as_os_str().to_str())
            .map(str::to_string)
    }
    .ok_or_else(|| Error::Parse("Cannot determine status directory".into()))?;

    if !config.is_valid_status(&status_dir) {
        return Err(Error::InvalidStatus {
            status: status_dir,
            valid: config.statuses.list.clone(),
        });
    }
    Ok(status_dir)
}

/// Derive parent ID by stripping the last `.N` suffix.
/// `task-1.2` → `Some("task-1")`, `task-1` → `None`.
pub fn derive_parent_id(id: &str) -> Option<String> {
    id.rfind('.').map(|i| id[..i].to_string())
}

// ── Frontmatter parsing ──────────────────────────────────────────────────────

fn split_frontmatter(content: &str) -> Result<(Frontmatter, String)> {
    let content = content.trim_start_matches('\n');

    if !content.starts_with("---\n") {
        return Err(Error::Parse(
            "Missing YAML frontmatter: file must begin with '---'".into(),
        ));
    }

    let rest = &content[4..]; // skip opening "---\n"

    let (yaml_end, body_start) = if let Some(pos) = rest.find("\n---\n") {
        (pos, pos + 5)
    } else if rest.ends_with("\n---") {
        (rest.len() - 4, rest.len())
    } else {
        return Err(Error::Parse("Frontmatter has no closing '---'".into()));
    };

    let yaml_str = &rest[..yaml_end];
    let body = rest[body_start..].trim_start_matches('\n').to_string();

    let frontmatter: Frontmatter = serde_yaml::from_str(yaml_str)
        .map_err(|e| Error::Parse(format!("Invalid YAML frontmatter: {e}")))?;

    Ok((frontmatter, body))
}

fn validate_no_path_fields(content: &str) -> Result<()> {
    let Some(yaml_str) = extract_frontmatter_str(content) else {
        return Ok(());
    };
    let Ok(value) = serde_yaml::from_str::<serde_yaml::Value>(yaml_str) else {
        return Ok(());
    };
    if let Some(mapping) = value.as_mapping() {
        for &field in PATH_DERIVED_FIELDS {
            if mapping.contains_key(&serde_yaml::Value::String(field.to_string())) {
                return Err(Error::PathFieldInFrontmatter(field.to_string()));
            }
        }
    }
    Ok(())
}

fn extract_frontmatter_str(content: &str) -> Option<&str> {
    let content = content.trim_start_matches('\n');
    if !content.starts_with("---\n") {
        return None;
    }
    let rest = &content[4..];
    let end = rest
        .find("\n---\n")
        .or_else(|| rest.ends_with("\n---").then(|| rest.len() - 4))?;
    Some(&rest[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_derive_parent_id() {
        assert_eq!(derive_parent_id("task-1"), None);
        assert_eq!(derive_parent_id("task-1.1"), Some("task-1".into()));
        assert_eq!(derive_parent_id("task-1.1.2"), Some("task-1.1".into()));
        assert_eq!(derive_parent_id("milestone-1"), None);
    }

    #[test]
    fn test_split_frontmatter() {
        let content = "---\ntitle: Test\nassignee: alice\ncreated_at: '2024-01-01T00:00:00Z'\nupdated_at: '2024-01-01T00:00:00Z'\n---\n\nBody text here.\n";
        let (fm, body) = split_frontmatter(content).unwrap();
        assert_eq!(fm.title, "Test");
        assert_eq!(fm.assignee, Some("alice".into()));
        assert_eq!(body.trim_end(), "Body text here.");
    }

    #[test]
    fn test_reject_path_fields_in_frontmatter() {
        let content = "---\ntitle: Test\nstatus: done\ncreated_at: '2024-01-01T00:00:00Z'\nupdated_at: '2024-01-01T00:00:00Z'\n---\n";
        assert!(validate_no_path_fields(content).is_err());
    }
}
