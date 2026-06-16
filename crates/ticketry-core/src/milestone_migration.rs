//! Milestone format migration (task-95).
//!
//! Converts the legacy milestone representation (`.milestone.md` files,
//! `is_milestone: true`, and `milestones: []` frontmatter) to the generalized
//! ticket-type + relations model (`ticket_type: milestone`, `relations.contains`).

use std::path::{Path, PathBuf};

use crate::{parser, Database, Result, Ticket};

/// A ticket file that still uses the legacy milestone format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyMilestoneIndicator {
    pub path: PathBuf,
    /// Human-readable reasons (e.g. "`.milestone.md` extension").
    pub reasons: Vec<&'static str>,
}

/// Scan the repository for ticket files that need milestone migration.
pub fn find_legacy_files(repo_root: &Path) -> Result<Vec<LegacyMilestoneIndicator>> {
    let mut found = Vec::new();
    for path in parser::scan_repo(repo_root)? {
        let content = match std::fs::read_to_string(&path) {
            Ok(c) => c,
            Err(_) => continue,
        };
        if let Some(reasons) = legacy_reasons(&path, &content) {
            found.push(LegacyMilestoneIndicator { path, reasons });
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

/// Returns the legacy indicators present in a file, or `None` when already migrated.
pub fn legacy_reasons(path: &Path, content: &str) -> Option<Vec<&'static str>> {
    let mut reasons = Vec::new();

    if path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(".milestone.md"))
    {
        reasons.push("`.milestone.md` file extension");
    }

    let (fm, _) = parser::split_frontmatter(content).ok()?;

    if fm.is_milestone {
        reasons.push("`is_milestone: true` frontmatter field");
    }

    if !fm.milestones.is_empty() {
        reasons.push("`milestones` frontmatter field");
    }

    if reasons.is_empty() {
        None
    } else {
        Some(reasons)
    }
}

/// Migrate one ticket file to the new format. Returns the final path (after any
/// rename). When the file is already migrated, returns `Ok(None)`.
pub fn migrate_file(path: &Path, branch: &str) -> Result<Option<PathBuf>> {
    let content = std::fs::read_to_string(path)?;
    if legacy_reasons(path, &content).is_none() {
        return Ok(None);
    }

    let mut ticket = parser::parse_ticket_content(&content, path, branch)?;
    apply_migration(&mut ticket);

    let new_path = task_path_from_milestone(path);
    let rendered = parser::render_ticket(&ticket)?;
    if new_path != path {
        std::fs::write(&new_path, &rendered)?;
        std::fs::remove_file(path)?;
    } else {
        std::fs::write(path, &rendered)?;
    }

    Ok(Some(new_path))
}

/// Migrate all legacy milestone files in `repo_root`, re-index each change.
/// Returns the number of files modified.
pub fn migrate_all(db: &Database, repo_root: &Path, branch: &str) -> Result<usize> {
    let legacy = find_legacy_files(repo_root)?;
    let mut count = 0;
    for item in legacy {
        if migrate_file(&item.path, branch)?.is_some() {
            count += 1;
        }
    }
    if count > 0 {
        crate::reindex_branch(db, repo_root, branch)?;
    }
    Ok(count)
}

/// Apply the new-format fields to an in-memory ticket (does not write to disk).
pub fn apply_migration(ticket: &mut Ticket) {
    if ticket.is_milestone || ticket.ticket_type.as_deref() == Some("milestone") {
        ticket.is_milestone = false;
        ticket.ticket_type = Some("milestone".to_string());
    }

    if !ticket.milestones.is_empty() {
        let contains = ticket.relations.entry("contains".to_string()).or_default();
        for ms in &ticket.milestones {
            if !contains.contains(ms) {
                contains.push(ms.clone());
            }
        }
        ticket.milestones.clear();
    }
}

/// Derive runtime milestone membership from frontmatter fields.
pub fn normalize_milestone_fields(
    is_milestone: bool,
    ticket_type: &Option<String>,
    milestones: &mut Vec<String>,
    relations: &std::collections::BTreeMap<String, Vec<String>>,
) -> bool {
    let is_ms = is_milestone || ticket_type.as_deref() == Some("milestone");
    if milestones.is_empty() {
        if let Some(contains) = relations.get("contains") {
            *milestones = contains.clone();
        }
    }
    is_ms
}

fn task_path_from_milestone(path: &Path) -> PathBuf {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if let Some(stem) = name.strip_suffix(".milestone.md") {
        path.with_file_name(format!("{stem}.task.md"))
    } else {
        path.to_path_buf()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use std::collections::{BTreeMap, HashMap};
    use tempfile::TempDir;

    fn sample_milestone_content() -> String {
        "---\n\
id: ms-uuid-1\n\
slug: milestone-1\n\
status: todo\n\
is_milestone: true\n\
title: Sprint 1\n\
created_at: '2024-01-01T00:00:00Z'\n\
updated_at: '2024-01-01T00:00:00Z'\n\
---\n"
            .to_string()
    }

    fn sample_task_with_milestones() -> String {
        "---\n\
id: task-uuid-1\n\
slug: task-1\n\
status: todo\n\
title: Do work\n\
milestones:\n\
- ms-uuid-1\n\
created_at: '2024-01-01T00:00:00Z'\n\
updated_at: '2024-01-01T00:00:00Z'\n\
---\n"
            .to_string()
    }

    #[test]
    fn legacy_reasons_detects_milestone_extension() {
        let path = Path::new("work/milestone-1.milestone.md");
        let reasons = legacy_reasons(path, &sample_milestone_content()).unwrap();
        assert!(reasons.iter().any(|r| r.contains("extension")));
    }

    #[test]
    fn legacy_reasons_detects_milestones_field() {
        let path = Path::new("work/task-1.task.md");
        let reasons = legacy_reasons(path, &sample_task_with_milestones()).unwrap();
        assert!(reasons.iter().any(|r| r.contains("milestones")));
    }

    #[test]
    fn legacy_reasons_none_for_migrated_format() {
        let content = "---\n\
id: ms-uuid-1\n\
slug: milestone-1\n\
status: todo\n\
ticket_type: milestone\n\
title: Sprint 1\n\
created_at: '2024-01-01T00:00:00Z'\n\
updated_at: '2024-01-01T00:00:00Z'\n\
---\n";
        let path = Path::new("work/milestone-1.task.md");
        assert!(legacy_reasons(path, content).is_none());
    }

    #[test]
    fn migrate_renames_milestone_file_and_sets_ticket_type() {
        let dir = TempDir::new().unwrap();
        let work = dir.path().join("work");
        std::fs::create_dir_all(&work).unwrap();
        let old = work.join("milestone-1.milestone.md");
        std::fs::write(&old, sample_milestone_content()).unwrap();

        let new = migrate_file(&old, "main").unwrap().unwrap();
        assert_eq!(new, work.join("milestone-1.task.md"));
        assert!(!old.exists());
        assert!(new.exists());

        let content = std::fs::read_to_string(&new).unwrap();
        assert!(content.contains("ticket_type: milestone"));
        assert!(!content.contains("is_milestone"));
    }

    #[test]
    fn migrate_converts_milestones_to_relations() {
        let dir = TempDir::new().unwrap();
        let work = dir.path().join("work");
        std::fs::create_dir_all(&work).unwrap();
        let path = work.join("task-1.task.md");
        std::fs::write(&path, sample_task_with_milestones()).unwrap();

        migrate_file(&path, "main").unwrap();
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("relations:"));
        assert!(content.contains("contains:"));
        assert!(content.contains("ms-uuid-1"));
        assert!(!content.contains("milestones:"));
    }

    #[test]
    fn migrate_is_idempotent() {
        let dir = TempDir::new().unwrap();
        let work = dir.path().join("work");
        std::fs::create_dir_all(&work).unwrap();
        let path = work.join("task-1.task.md");
        std::fs::write(&path, sample_task_with_milestones()).unwrap();

        assert!(migrate_file(&path, "main").unwrap().is_some());
        assert!(migrate_file(&path, "main").unwrap().is_none());
    }

    #[test]
    fn normalize_milestone_fields_derives_from_relations() {
        let mut milestones = Vec::new();
        let mut relations = BTreeMap::new();
        relations.insert("contains".to_string(), vec!["ms-1".to_string()]);
        let is_ms = normalize_milestone_fields(false, &None, &mut milestones, &relations);
        assert!(!is_ms);
        assert_eq!(milestones, vec!["ms-1".to_string()]);
    }

    #[test]
    fn normalize_milestone_fields_derives_is_milestone_from_type() {
        let mut milestones = Vec::new();
        let relations = BTreeMap::new();
        let is_ms = normalize_milestone_fields(
            false,
            &Some("milestone".to_string()),
            &mut milestones,
            &relations,
        );
        assert!(is_ms);
    }

    #[test]
    fn apply_migration_clears_legacy_fields() {
        let mut ticket = Ticket {
            id: "id".to_string(),
            slug: "milestone-1".to_string(),
            status: "todo".to_string(),
            parent_id: None,
            is_milestone: true,
            title: "T".to_string(),
            assignee: None,
            labels: vec![],
            milestones: vec!["ms-1".to_string()],
            relations: BTreeMap::new(),
            depends_on: vec![],
            priority: None,
            acceptance_criteria: vec![],
            plan: None,
            notes: vec![],
            final_summary: None,
            references: vec![],
            ticket_type: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            extra: HashMap::new(),
            path: PathBuf::from("work/milestone-1.milestone.md"),
            branch: "main".to_string(),
            description: String::new(),
        };
        apply_migration(&mut ticket);
        assert!(!ticket.is_milestone);
        assert_eq!(ticket.ticket_type.as_deref(), Some("milestone"));
        assert!(ticket.milestones.is_empty());
        assert_eq!(
            ticket.relations.get("contains"),
            Some(&vec!["ms-1".to_string()])
        );
    }
}
