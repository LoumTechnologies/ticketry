use std::path::{Path, PathBuf};

use chrono::Utc;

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

/// Resolve the initial ticket body from a template file, if present.
pub fn resolve_body_from_template(
    repo_root: &Path,
    ticket_type: Option<&str>,
    title: &str,
    slug: &str,
    assignee: Option<&str>,
) -> String {
    let Some(template) = load_body_template(repo_root, ticket_type) else {
        return String::new();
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
        let dir = std::env::temp_dir().join(format!(
            "ticketry-template-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(load_body_template(&dir, Some("epic")).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn resolve_body_from_template_reads_file() {
        let dir = std::env::temp_dir().join(format!(
            "ticketry-template-test-{}",
            uuid::Uuid::new_v4()
        ));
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