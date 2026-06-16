use chrono::Utc;
use std::path::{Path, PathBuf};
use uuid::Uuid;

use crate::{
    error::{Error, Result},
    ticket::{AcItem, Frontmatter, Ticket},
};

// ── Public entry points ──────────────────────────────────────────────────────

pub fn parse_ticket_file(path: &Path, branch: &str) -> Result<Ticket> {
    let content = std::fs::read_to_string(path)?;
    parse_ticket_content(&content, path, branch)
}

pub fn parse_ticket_content(content: &str, path: &Path, branch: &str) -> Result<Ticket> {
    let (frontmatter, description) = split_frontmatter(content)?;

    // Backward compat: if slug is empty (old files), default to id.
    let slug = if frontmatter.slug.is_empty() {
        frontmatter.id.clone()
    } else {
        frontmatter.slug
    };

    let mut milestones = frontmatter.milestones;
    let relations = frontmatter.relations;
    let is_milestone = crate::milestone_migration::normalize_milestone_fields(
        frontmatter.is_milestone,
        &frontmatter.ticket_type,
        &mut milestones,
        &relations,
    );

    Ok(Ticket {
        id: frontmatter.id,
        slug,
        status: frontmatter.status,
        parent_id: frontmatter.parent_id,
        is_milestone,
        path: path.to_path_buf(),
        branch: branch.to_string(),
        title: frontmatter.title,
        assignee: frontmatter.assignee,
        labels: frontmatter.labels,
        milestones,
        relations,
        depends_on: frontmatter.depends_on,
        priority: frontmatter.priority,
        acceptance_criteria: frontmatter.acceptance_criteria,
        plan: frontmatter.plan,
        notes: frontmatter.notes,
        final_summary: frontmatter.final_summary,
        references: frontmatter.references,
        ticket_type: frontmatter.ticket_type,
        extra: frontmatter.extra,
        created_at: frontmatter.created_at,
        updated_at: frontmatter.updated_at,
        description,
    })
}

/// Render a ticket back to its on-disk markdown representation.
pub fn render_ticket(ticket: &Ticket) -> String {
    let fm = Frontmatter {
        id: ticket.id.clone(),
        slug: ticket.slug.clone(),
        status: ticket.status.clone(),
        parent_id: ticket.parent_id.clone(),
        is_milestone: ticket.is_milestone,
        title: ticket.title.clone(),
        assignee: ticket.assignee.clone(),
        labels: ticket.labels.clone(),
        milestones: ticket.milestones.clone(),
        relations: ticket.relations.clone(),
        depends_on: ticket.depends_on.clone(),
        priority: ticket.priority.clone(),
        acceptance_criteria: ticket.acceptance_criteria.clone(),
        plan: ticket.plan.clone(),
        notes: ticket.notes.clone(),
        final_summary: ticket.final_summary.clone(),
        references: ticket.references.clone(),
        ticket_type: ticket.ticket_type.clone(),
        extra: ticket.extra.clone(),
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
/// The `id` is auto-generated as a UUID v4. The `slug` is the human-readable label.
#[allow(clippy::too_many_arguments)]
pub fn new_ticket_content(
    slug: &str,
    status: &str,
    parent_id: Option<&str>,
    is_milestone: bool,
    title: &str,
    milestones: &[String],
    depends_on: &[String],
    dod: &[String],
    ticket_type: Option<&str>,
    body: Option<&str>,
) -> String {
    let now = Utc::now();
    let id = Uuid::new_v4().to_string();
    let acceptance_criteria = dod
        .iter()
        .map(|t| AcItem {
            text: t.clone(),
            done: false,
        })
        .collect();
    let fm = Frontmatter {
        id,
        slug: slug.to_string(),
        status: status.to_string(),
        parent_id: parent_id.map(str::to_string),
        is_milestone,
        title: title.to_string(),
        assignee: None,
        labels: vec![],
        milestones: milestones.to_vec(),
        relations: std::collections::BTreeMap::new(),
        depends_on: depends_on.to_vec(),
        priority: None,
        acceptance_criteria,
        plan: None,
        notes: vec![],
        final_summary: None,
        references: vec![],
        ticket_type: ticket_type.map(str::to_string),
        extra: std::collections::HashMap::new(),
        created_at: now,
        updated_at: now,
    };
    let yaml = serde_yaml::to_string(&fm).unwrap_or_default();
    match body {
        Some(b) if !b.is_empty() => format!("---\n{yaml}---\n\n{b}"),
        _ => format!("---\n{yaml}---\n\n"),
    }
}

/// Edit the `status:` field in a ticket file in-place without moving or renaming the file.
pub fn set_status_in_frontmatter(path: &Path, new_status: &str) -> Result<()> {
    let content = std::fs::read_to_string(path)?;
    let (mut fm, description) = split_frontmatter(&content)?;
    fm.status = new_status.to_string();
    let yaml = serde_yaml::to_string(&fm).unwrap_or_default();
    let new_content = if description.is_empty() {
        format!("---\n{yaml}---\n")
    } else {
        format!("---\n{yaml}---\n\n{description}")
    };
    std::fs::write(path, new_content)?;
    Ok(())
}

/// Walk the entire repository for `*.task.md` and `*.milestone.md` files,
/// respecting `.gitignore` and `.ticketryignore`.
pub fn scan_repo(repo_root: &Path) -> Result<Vec<PathBuf>> {
    let walk = ignore::WalkBuilder::new(repo_root)
        .hidden(false)
        .add_custom_ignore_filename(".ticketryignore")
        .build();

    let mut paths = vec![];
    for entry in walk {
        match entry {
            Ok(e) if e.file_type().map(|ft| ft.is_file()).unwrap_or(false) => {
                let path = e.into_path();
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name.ends_with(".task.md")
                    || name.ends_with(".milestone.md")
                    || name.ends_with(".doc.md")
                    || name.ends_with(".decision.md")
                {
                    paths.push(path);
                }
            }
            _ => {}
        }
    }
    Ok(paths)
}

// ── Frontmatter parsing ──────────────────────────────────────────────────────

pub fn split_frontmatter(content: &str) -> Result<(Frontmatter, String)> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_frontmatter() {
        let content = "---\nid: task-1\nstatus: todo\ntitle: Test\nassignee: alice\ncreated_at: '2024-01-01T00:00:00Z'\nupdated_at: '2024-01-01T00:00:00Z'\n---\n\nBody text here.\n";
        let (fm, body) = split_frontmatter(content).unwrap();
        assert_eq!(fm.id, "task-1");
        // slug defaults to empty for backward compat; parser fills from id
        assert_eq!(fm.slug, "");
        assert_eq!(fm.status, "todo");
        assert_eq!(fm.title, "Test");
        assert_eq!(fm.assignee, Some("alice".into()));
        assert_eq!(body.trim_end(), "Body text here.");
    }

    #[test]
    fn test_split_frontmatter_with_slug() {
        let content = "---\nid: abc-123\nslug: task-1\nstatus: todo\ntitle: Test\ncreated_at: '2024-01-01T00:00:00Z'\nupdated_at: '2024-01-01T00:00:00Z'\n---\n";
        let (fm, _body) = split_frontmatter(content).unwrap();
        assert_eq!(fm.id, "abc-123");
        assert_eq!(fm.slug, "task-1");
        assert_eq!(fm.status, "todo");
    }

    #[test]
    fn test_parse_roundtrip() {
        let content = new_ticket_content(
            "task-1",
            "todo",
            None,
            false,
            "My ticket",
            &[],
            &[],
            &[],
            None,
            None,
        );
        let tmp = std::env::temp_dir().join("test_ticket.task.md");
        std::fs::write(&tmp, content).unwrap();
        let ticket = parse_ticket_file(&tmp, "main").unwrap();
        // id should be a UUID (not sequential)
        assert!(ticket.id.contains('-'));
        assert_eq!(ticket.slug, "task-1");
        assert_eq!(ticket.status, "todo");
        assert_eq!(ticket.title, "My ticket");
        std::fs::remove_file(&tmp).ok();
    }

    #[test]
    fn test_set_status_in_frontmatter() {
        let content =
            new_ticket_content("task-1", "todo", None, false, "Test", &[], &[], &[], None, None);
        let tmp = std::env::temp_dir().join("test_status.task.md");
        std::fs::write(&tmp, content).unwrap();
        set_status_in_frontmatter(&tmp, "done").unwrap();
        let ticket = parse_ticket_file(&tmp, "main").unwrap();
        assert_eq!(ticket.status, "done");
        std::fs::remove_file(&tmp).ok();
    }

    #[test]
    fn test_relations_roundtrip() {
        // A ticket carrying both a `relations` map and a `milestones` list must
        // round-trip (parse → render → parse) without data loss, and the two
        // representations must remain independent.
        let content = "---\n\
            id: abc-123\n\
            slug: task-1\n\
            status: todo\n\
            title: Test\n\
            milestones:\n\
            - ms-uuid-1\n\
            relations:\n\
            \x20\x20contains:\n\
            \x20\x20- src-uuid-1\n\
            \x20\x20- src-uuid-2\n\
            \x20\x20blocks:\n\
            \x20\x20- src-uuid-3\n\
            created_at: '2024-01-01T00:00:00Z'\n\
            updated_at: '2024-01-01T00:00:00Z'\n\
            ---\n\
            \nBody.\n";
        let tmp = std::env::temp_dir().join("test_relations_roundtrip.task.md");
        std::fs::write(&tmp, content).unwrap();
        let ticket = parse_ticket_file(&tmp, "main").unwrap();

        // milestones still parse independently.
        assert_eq!(ticket.milestones, vec!["ms-uuid-1".to_string()]);
        // relations parse into a map keyed by relation name.
        assert_eq!(
            ticket.relations.get("contains"),
            Some(&vec!["src-uuid-1".to_string(), "src-uuid-2".to_string()])
        );
        assert_eq!(
            ticket.relations.get("blocks"),
            Some(&vec!["src-uuid-3".to_string()])
        );

        // Render and re-parse: nothing lost.
        let rendered = render_ticket(&ticket);
        std::fs::write(&tmp, &rendered).unwrap();
        let reparsed = parse_ticket_file(&tmp, "main").unwrap();
        assert_eq!(reparsed.milestones, ticket.milestones);
        assert_eq!(reparsed.relations, ticket.relations);
        std::fs::remove_file(&tmp).ok();
    }

    #[test]
    fn test_new_ticket_content_includes_body() {
        let content = new_ticket_content(
            "task-1",
            "todo",
            None,
            false,
            "Test",
            &[],
            &[],
            &[],
            None,
            Some("Template body here."),
        );
        assert!(content.ends_with("Template body here.\n") || content.ends_with("Template body here."));
        let (fm, body) = split_frontmatter(&content).unwrap();
        assert_eq!(fm.slug, "task-1");
        assert_eq!(body.trim(), "Template body here.");
    }

    #[test]
    fn test_no_relations_field_when_empty() {
        // Tickets without relations must not emit an empty `relations:` key.
        let content =
            new_ticket_content("task-1", "todo", None, false, "T", &[], &[], &[], None, None);
        assert!(!content.contains("relations"));
    }

    #[test]
    fn test_milestones_roundtrip_unchanged() {
        // Guard: a ticket with only `milestones` (no relations) round-trips
        // exactly as before — relations must not perturb existing behavior.
        let content = "---\n\
            id: abc-123\n\
            slug: task-1\n\
            status: todo\n\
            title: Test\n\
            milestones:\n\
            - ms-uuid-1\n\
            - ms-uuid-2\n\
            created_at: '2024-01-01T00:00:00Z'\n\
            updated_at: '2024-01-01T00:00:00Z'\n\
            ---\n";
        let tmp = std::env::temp_dir().join("test_ms_roundtrip_unchanged.task.md");
        std::fs::write(&tmp, content).unwrap();
        let ticket = parse_ticket_file(&tmp, "main").unwrap();
        assert_eq!(
            ticket.milestones,
            vec!["ms-uuid-1".to_string(), "ms-uuid-2".to_string()]
        );
        assert!(ticket.relations.is_empty());
        let rendered = render_ticket(&ticket);
        assert!(rendered.contains("milestones:"));
        assert!(!rendered.contains("relations:"));
        std::fs::remove_file(&tmp).ok();
    }

    #[test]
    fn test_backward_compat_old_ticket_without_slug() {
        // Old format ticket with no slug field — slug should default to id.
        let content = "---\nid: task-51\nstatus: done\ntitle: Auto-import\ncreated_at: '2024-01-01T00:00:00Z'\nupdated_at: '2024-01-01T00:00:00Z'\n---\n";
        let tmp = std::env::temp_dir().join("test_old_ticket.task.md");
        std::fs::write(&tmp, content).unwrap();
        let ticket = parse_ticket_file(&tmp, "main").unwrap();
        assert_eq!(ticket.id, "task-51");
        assert_eq!(ticket.slug, "task-51"); // defaults to id
        std::fs::remove_file(&tmp).ok();
    }
}
