//! Markdown transclusion: resolve `@path/to/file.md` includes in ticket bodies.
//!
//! A line consisting solely of `@<path>` (optional surrounding whitespace) is
//! replaced inline with the referenced file's contents. Paths are relative to
//! the repository root, matching the `@AGENTS.md` convention used by
//! `ticketry init`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::parser::split_frontmatter;

/// Maximum nesting depth for transitive includes.
const MAX_DEPTH: usize = 32;

/// Resolve all `@path` transclusions in `body`.
///
/// Paths are relative to `repo_root`. Included ticket files (`.task.md` /
/// `.milestone.md`, or any file whose content starts with YAML frontmatter)
/// contribute only their Markdown body. Circular includes and missing files
/// are replaced with bracketed error markers.
pub fn resolve_transclusions(body: &str, repo_root: &Path) -> String {
    let mut stack = HashSet::new();
    resolve_transclusions_inner(body, repo_root, &mut stack, 0)
}

fn resolve_transclusions_inner(
    body: &str,
    repo_root: &Path,
    stack: &mut HashSet<PathBuf>,
    depth: usize,
) -> String {
    if depth >= MAX_DEPTH {
        return "[max include depth exceeded]".to_string();
    }

    let mut out = String::new();
    for line in body.split_inclusive('\n') {
        let line_no_nl = line.strip_suffix('\n').unwrap_or(line);
        if let Some(rel_path) = parse_include_line(line_no_nl) {
            let content = resolve_file(rel_path, repo_root, stack, depth);
            out.push_str(&content);
            if line.ends_with('\n') && !content.ends_with('\n') {
                out.push('\n');
            }
        } else {
            out.push_str(line);
        }
    }
    out
}

/// Returns the include path when `line` is a standalone `@path` directive.
fn parse_include_line(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    if !trimmed.starts_with('@') {
        return None;
    }
    let path = &trimmed[1..];
    if path.is_empty() || path.contains(char::is_whitespace) || !path.contains('.') {
        return None;
    }
    Some(path)
}

fn resolve_file(
    rel_path: &str,
    repo_root: &Path,
    stack: &mut HashSet<PathBuf>,
    depth: usize,
) -> String {
    let abs = match safe_path(repo_root, rel_path) {
        Some(p) => p,
        None => return format!("[missing include: {rel_path}]"),
    };

    if stack.contains(&abs) {
        return format!("[circular include: {rel_path}]");
    }

    let raw = match std::fs::read_to_string(&abs) {
        Ok(c) => c,
        Err(_) => return format!("[missing include: {rel_path}]"),
    };

    let content = extract_includable_body(&abs, &raw);

    stack.insert(abs.clone());
    let resolved = resolve_transclusions_inner(&content, repo_root, stack, depth + 1);
    stack.remove(&abs);
    resolved
}

fn extract_includable_body(path: &Path, raw: &str) -> String {
    let is_ticket_file = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| {
            n.ends_with(".task.md")
                || n.ends_with(".milestone.md")
                || n.ends_with(".doc.md")
                || n.ends_with(".decision.md")
        });

    if is_ticket_file || raw.starts_with("---\n") {
        match split_frontmatter(raw) {
            Ok((_, body)) => body,
            Err(_) => raw.to_string(),
        }
    } else {
        raw.to_string()
    }
}

fn safe_path(repo_root: &Path, rel_path: &str) -> Option<PathBuf> {
    if Path::new(rel_path).is_absolute() {
        return None;
    }
    let joined = repo_root.join(rel_path);
    let canonical = joined.canonicalize().ok()?;
    let root = repo_root
        .canonicalize()
        .unwrap_or_else(|_| repo_root.to_path_buf());
    canonical.starts_with(&root).then_some(canonical)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    #[test]
    fn standalone_include_line_is_recognized() {
        assert_eq!(parse_include_line("@AGENTS.md"), Some("AGENTS.md"));
        assert_eq!(parse_include_line("  @docs/note.md  "), Some("docs/note.md"));
    }

    #[test]
    fn inline_mentions_are_not_includes() {
        assert_eq!(parse_include_line("@Sonnet take this"), None);
        assert_eq!(parse_include_line("See @file.md for details"), None);
        assert_eq!(parse_include_line("@mention"), None);
    }

    #[test]
    fn resolves_single_include() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "snippet.md", "Hello from snippet.\n");
        let body = "Intro\n\n@snippet.md\n\nOutro\n";
        let resolved = resolve_transclusions(body, tmp.path());
        assert_eq!(resolved, "Intro\n\nHello from snippet.\n\nOutro\n");
    }

    #[test]
    fn resolves_nested_includes() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "inner.md", "inner content\n");
        write(tmp.path(), "outer.md", "before\n@inner.md\nafter\n");
        let body = "@outer.md\n";
        let resolved = resolve_transclusions(body, tmp.path());
        assert_eq!(resolved, "before\ninner content\nafter\n");
    }

    #[test]
    fn missing_include_replaced_with_marker() {
        let tmp = tempfile::tempdir().unwrap();
        let body = "@no-such-file.md\n";
        let resolved = resolve_transclusions(body, tmp.path());
        assert_eq!(resolved, "[missing include: no-such-file.md]\n");
    }

    #[test]
    fn circular_include_replaced_with_marker() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "a.md", "@b.md\n");
        write(tmp.path(), "b.md", "@a.md\n");
        let resolved = resolve_transclusions("@a.md\n", tmp.path());
        assert!(resolved.contains("[circular include: a.md]"));
    }

    #[test]
    fn ticket_file_includes_body_only() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "work/task-1.task.md",
            "---\nid: abc\nslug: task-1\nstatus: todo\ntitle: T\ncreated_at: '2024-01-01T00:00:00Z'\nupdated_at: '2024-01-01T00:00:00Z'\n---\n\nIncluded body.\n",
        );
        let resolved = resolve_transclusions("@work/task-1.task.md\n", tmp.path());
        assert_eq!(resolved, "Included body.\n");
        assert!(!resolved.contains("slug:"));
    }

    #[test]
    fn paths_outside_repo_are_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "local.md", "ok\n");
        let body = "@../../../../etc/passwd\n";
        let resolved = resolve_transclusions(body, tmp.path());
        assert_eq!(resolved, "[missing include: ../../../../etc/passwd]\n");
    }

    #[test]
    fn non_include_lines_preserved() {
        let tmp = tempfile::tempdir().unwrap();
        let body = "Line one\n@Sonnet ping\nLine three\n";
        let resolved = resolve_transclusions(body, tmp.path());
        assert_eq!(resolved, body);
    }
}