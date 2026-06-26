use std::path::{Path, PathBuf};

use chrono::Utc;

/// Built-in ticket types that get default body templates when none are configured.
pub const BUILTIN_TEMPLATE_TYPES: &[&str] = &["task", "epic", "bug"];

/// task-123: built-in body template for the `decision` ticket type (ADR shape,
/// Nygard-style sections). Used as the fallback when no
/// `.ticketry/templates/decision.md` file exists.
pub const BUILTIN_DECISION_TEMPLATE: &str = "\
## Context

What is the issue motivating this decision?

## Options

What options were considered, and what are their tradeoffs?

## Decision

What is the change we are proposing and/or doing?

## Consequences

What becomes easier or more difficult because of this change?
";

/// task-123: built-in body template for the `doc` ticket type. Used as the
/// fallback when no `.ticketry/templates/doc.md` file exists.
pub const BUILTIN_DOC_TEMPLATE: &str = "\
## Overview

What does this document cover?

## Details

";

/// task-123: single source of truth for built-in body templates. Returns the
/// default template string for first-class ticket types (`decision`, `doc`)
/// that work without any `[[ticket_types]]` config. A user-supplied
/// `.ticketry/templates/<type>.md` always wins (see `resolve_body_from_template`);
/// this is only the fallback.
pub fn builtin_body_template(ticket_type: &str) -> Option<&'static str> {
    match ticket_type {
        "decision" => Some(BUILTIN_DECISION_TEMPLATE),
        "doc" => Some(BUILTIN_DOC_TEMPLATE),
        _ => None,
    }
}

/// Variables available for substitution in `.ticketry/templates/*.md` files.
pub struct TemplateVars<'a> {
    pub title: &'a str,
    pub slug: &'a str,
    pub date: &'a str,
    pub assignee: &'a str,
}

/// Path to the body template for a ticket type.
///
/// Uses `.ticketry/templates/<type>.md` when `ticket_type` is set, otherwise
/// `.ticketry/templates/default.md`.
pub fn body_template_path(repo_root: &Path, ticket_type: Option<&str>) -> PathBuf {
    let filename = match ticket_type {
        Some(t) => format!("{t}.md"),
        None => "default.md".to_string(),
    };
    repo_root.join(".ticketry").join("templates").join(filename)
}

/// Load a body template if the file exists; returns `None` when absent or unreadable.
pub fn load_body_template(repo_root: &Path, ticket_type: Option<&str>) -> Option<String> {
    let path = body_template_path(repo_root, ticket_type);
    if path.is_file() {
        std::fs::read_to_string(&path).ok()
    } else {
        None
    }
}

/// Replace known `{{variable}}` placeholders; unknown placeholders are left as-is.
pub fn substitute_template_vars(template: &str, vars: &TemplateVars<'_>) -> String {
    template
        .replace("{{title}}", vars.title)
        .replace("{{slug}}", vars.slug)
        .replace("{{date}}", vars.date)
        .replace("{{assignee}}", vars.assignee)
}

/// Write missing body templates under `.ticketry/templates/`.
///
/// `content_for` returns the template body for a type name; types with no
/// content are skipped. Existing files are never overwritten.
pub fn scaffold_body_templates(
    repo_root: &Path,
    type_names: &[impl AsRef<str>],
    content_for: impl Fn(&str) -> Option<&str>,
) -> std::io::Result<Vec<PathBuf>> {
    let templates_dir = repo_root.join(".ticketry").join("templates");
    std::fs::create_dir_all(&templates_dir)?;

    let mut created = Vec::new();
    for type_name in type_names {
        let type_name = type_name.as_ref();
        let Some(content) = content_for(type_name) else {
            continue;
        };
        let path = templates_dir.join(format!("{type_name}.md"));
        if path.exists() {
            continue;
        }
        std::fs::write(&path, content)?;
        created.push(path);
    }
    Ok(created)
}

/// Resolve the initial ticket body from a template file, if present.
pub fn resolve_body_from_template(
    repo_root: &Path,
    ticket_type: Option<&str>,
    title: &str,
    slug: &str,
    assignee: Option<&str>,
) -> String {
    // task-123: a filesystem template (`.ticketry/templates/<type>.md`) always
    // wins; built-in templates (decision/doc) are only the fallback when no such
    // file exists.
    let template = match load_body_template(repo_root, ticket_type) {
        Some(t) => t,
        None => match ticket_type.and_then(builtin_body_template) {
            Some(builtin) => builtin.to_string(),
            None => return String::new(),
        },
    };
    let date = Utc::now().to_rfc3339();
    substitute_template_vars(
        &template,
        &TemplateVars {
            title,
            slug,
            date: &date,
            assignee: assignee.unwrap_or(""),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_template_path_uses_type_filename() {
        let root = Path::new("/repo");
        assert_eq!(
            body_template_path(root, Some("epic")),
            PathBuf::from("/repo/.ticketry/templates/epic.md")
        );
    }

    #[test]
    fn body_template_path_uses_default_when_no_type() {
        let root = Path::new("/repo");
        assert_eq!(
            body_template_path(root, None),
            PathBuf::from("/repo/.ticketry/templates/default.md")
        );
    }

    #[test]
    fn substitute_known_variables() {
        let vars = TemplateVars {
            title: "My Epic",
            slug: "epic-1",
            date: "2026-06-16T12:00:00Z",
            assignee: "alice",
        };
        let out = substitute_template_vars(
            "# {{title}}\n\nSlug: {{slug}}\nDate: {{date}}\nOwner: {{assignee}}",
            &vars,
        );
        assert_eq!(
            out,
            "# My Epic\n\nSlug: epic-1\nDate: 2026-06-16T12:00:00Z\nOwner: alice"
        );
    }

    #[test]
    fn unknown_variables_left_as_is() {
        let vars = TemplateVars {
            title: "T",
            slug: "task-1",
            date: "2026-06-16T12:00:00Z",
            assignee: "",
        };
        let out = substitute_template_vars("Hello {{unknown}}", &vars);
        assert_eq!(out, "Hello {{unknown}}");
    }

    #[test]
    fn load_body_template_missing_file_returns_none() {
        let dir =
            std::env::temp_dir().join(format!("ticketry-template-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(load_body_template(&dir, Some("epic")).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn scaffold_body_templates_creates_missing_files() {
        let dir =
            std::env::temp_dir().join(format!("ticketry-scaffold-test-{}", uuid::Uuid::new_v4()));
        let created = scaffold_body_templates(&dir, &["task", "epic"], |t| match t {
            "task" => Some("## Context\n"),
            "epic" => Some("## Goals\n"),
            _ => None,
        })
        .unwrap();
        assert_eq!(created.len(), 2);
        assert!(dir.join(".ticketry/templates/task.md").is_file());
        assert!(dir.join(".ticketry/templates/epic.md").is_file());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn scaffold_body_templates_skips_existing_files() {
        let dir =
            std::env::temp_dir().join(format!("ticketry-scaffold-test-{}", uuid::Uuid::new_v4()));
        let templates = dir.join(".ticketry/templates");
        std::fs::create_dir_all(&templates).unwrap();
        std::fs::write(templates.join("task.md"), "custom\n").unwrap();

        let created =
            scaffold_body_templates(&dir, &["task", "bug"], |_| Some("## New\n")).unwrap();
        assert_eq!(created.len(), 1);
        assert_eq!(
            std::fs::read_to_string(templates.join("task.md")).unwrap(),
            "custom\n"
        );
        assert!(templates.join("bug.md").is_file());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn resolve_body_from_template_reads_file() {
        let dir =
            std::env::temp_dir().join(format!("ticketry-template-test-{}", uuid::Uuid::new_v4()));
        let templates = dir.join(".ticketry/templates");
        std::fs::create_dir_all(&templates).unwrap();
        std::fs::write(
            templates.join("epic.md"),
            "## {{title}} ({{slug}})\n\nAssigned to {{assignee}}.",
        )
        .unwrap();

        let body = resolve_body_from_template(&dir, Some("epic"), "Big Epic", "epic-42", None);
        assert!(body.contains("## Big Epic (epic-42)"));
        assert!(body.contains("Assigned to ."));
        std::fs::remove_dir_all(&dir).ok();
    }
}
