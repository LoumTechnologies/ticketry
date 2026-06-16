use std::path::Path;

use crate::error::{Error, Result};
use crate::meta::TicketMeta;

/// Returns true when `path` ends with a known ticket entity extension.
pub fn is_ticket_path(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| {
            name.ends_with(".task.md")
                || name.ends_with(".milestone.md")
                || name.ends_with(".doc.md")
                || name.ends_with(".decision.md")
        })
}

/// Read and parse ticket metadata from a `.task.md` or `.milestone.md` file.
pub fn read_meta(path: &Path) -> Result<TicketMeta> {
    if !is_ticket_path(path) {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("<unknown>");
        return Err(Error::Parse(format!(
            "Not a ticket file (expected *.task.md, *.milestone.md, *.doc.md, or *.decision.md): {name}"
        )));
    }
    let content = std::fs::read_to_string(path)?;
    parse_meta(&content)
}

/// Parse ticket metadata from the full markdown file content.
pub fn parse_meta(content: &str) -> Result<TicketMeta> {
    let (mut meta, _body) = split_frontmatter(content)?;
    if meta.slug.is_empty() {
        meta.slug = meta.id.clone();
    }
    Ok(meta)
}

/// Split YAML frontmatter from the markdown body.
pub fn split_frontmatter(content: &str) -> Result<(TicketMeta, String)> {
    let content = content.trim_start_matches('\n');

    if !content.starts_with("---\n") {
        return Err(Error::Parse(
            "Missing YAML frontmatter: file must begin with '---'".into(),
        ));
    }

    let rest = &content[4..];

    let (yaml_end, body_start) = if let Some(pos) = rest.find("\n---\n") {
        (pos, pos + 5)
    } else if rest.ends_with("\n---") {
        (rest.len() - 4, rest.len())
    } else {
        return Err(Error::Parse("Frontmatter has no closing '---'".into()));
    };

    let yaml_str = &rest[..yaml_end];
    let body = rest[body_start..].trim_start_matches('\n').to_string();

    let meta: TicketMeta = serde_yaml::from_str(yaml_str)
        .map_err(|e| Error::Parse(format!("Invalid YAML frontmatter: {e}")))?;

    Ok((meta, body))
}
