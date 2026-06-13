//! Detects and normalizes ticket references in markdown files.
//!
//! Two operations:
//! 1. **Convert bare references to links** — finds bare slug/UUID mentions in
//!    markdown bodies and converts them to `[slug](relative/path)` links that
//!    render correctly on GitHub.
//! 2. **Fix stale links** — when a ticket file is moved/renamed, updates any
//!    markdown links pointing to the old path.

use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use crate::error::{Error, Result};
use crate::Database;

// ── Ticket index ─────────────────────────────────────────────────────────────

/// Maps ticket slugs and UUIDs to their file paths (relative to repo root).
#[derive(Debug, Clone, Default)]
pub struct TicketIndex {
    /// slug → relative file path (e.g. "task-42" → "work/task-42.task.md")
    pub slug_to_path: HashMap<String, String>,
    /// UUID → relative file path
    pub id_to_path: HashMap<String, String>,
}

impl TicketIndex {
    /// Build a ticket index from the database for the given branch.
    pub fn from_db(db: &Database, repo_root: &Path, branch: &str) -> Result<Self> {
        let filter = crate::TicketFilter::default();
        let tickets = db.query_tickets(&filter)?;

        let mut index = Self::default();
        for t in &tickets {
            if t.branch != branch {
                continue;
            }
            if let Ok(rel) = t.path.strip_prefix(repo_root) {
                let rel_str = rel.to_string_lossy().to_string();
                if !t.slug.is_empty() {
                    index.slug_to_path.insert(t.slug.clone(), rel_str.clone());
                }
                index.id_to_path.insert(t.id.clone(), rel_str);
            }
        }
        Ok(index)
    }

    /// Look up the relative path for a ticket by slug or UUID.
    pub fn resolve_path(&self, reference: &str) -> Option<&str> {
        self.slug_to_path
            .get(reference)
            .or_else(|| self.id_to_path.get(reference))
            .map(String::as_str)
    }

    /// All known slugs (for regex building).
    pub fn known_slugs(&self) -> Vec<&str> {
        self.slug_to_path.keys().map(String::as_str).collect()
    }

    /// All known UUIDs.
    pub fn known_ids(&self) -> Vec<&str> {
        self.id_to_path.keys().map(String::as_str).collect()
    }
}

// ── Regex patterns ───────────────────────────────────────────────────────────

/// Matches a markdown link: `[text](url)`. Groups: 1=text, 2=url.
static MD_LINK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\(([^)]+)\)").unwrap());

/// Matches a fenced code block start/end: ``` or ~~~
static FENCED_BLOCK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^( {0,3})(```+|~~~+)").unwrap());

/// Builds a regex that matches any known ticket slug surrounded by word boundaries.
fn build_slug_pattern(slugs: &[&str]) -> Regex {
    let mut escaped: Vec<String> = slugs.iter().map(|s| regex::escape(s)).collect();
    escaped.sort_by_key(|b| std::cmp::Reverse(b.len())); // longest first
    Regex::new(&format!(r"\b({})\b", escaped.join("|"))).unwrap()
}

/// Builds a regex that matches any known ticket UUID.
fn build_uuid_pattern(ids: &[&str]) -> Regex {
    let mut escaped: Vec<String> = ids.iter().map(|s| regex::escape(s)).collect();
    escaped.sort_by_key(|b| std::cmp::Reverse(b.len()));
    Regex::new(&format!(r"\b({})\b", escaped.join("|"))).unwrap()
}

// ── Internal types ───────────────────────────────────────────────────────────

/// Represents a markdown link span in a line of text.
#[derive(Debug)]
struct LinkSpan {
    start: usize,
    end: usize,
    text: String,
    url: String,
    is_image: bool,
}

// ── Result types ─────────────────────────────────────────────────────────────

/// Result of normalizing references in a single file.
#[derive(Debug, Clone, Default)]
pub struct NormalizeResult {
    /// The modified file content (unchanged if no modifications)
    pub content: String,
    /// Number of bare references converted to links
    pub bare_refs_fixed: usize,
    /// Number of stale links updated
    pub stale_links_fixed: usize,
}

impl NormalizeResult {
    pub fn unchanged(content: String) -> Self {
        Self {
            content,
            bare_refs_fixed: 0,
            stale_links_fixed: 0,
        }
    }

    pub fn is_modified(&self) -> bool {
        self.bare_refs_fixed > 0 || self.stale_links_fixed > 0
    }
}

// ── Public API ───────────────────────────────────────────────────────────────

/// Normalize ticket references in a single markdown file.
///
/// - Converts bare slug/UUID references to `[ref](relative/path)` markdown links
/// - Updates stale markdown links whose target ticket has moved
///
/// `file_path` must be relative to `repo_root`.
pub fn normalize_file(content: &str, index: &TicketIndex, file_path: &Path) -> NormalizeResult {
    if index.slug_to_path.is_empty() && index.id_to_path.is_empty() {
        return NormalizeResult::unchanged(content.to_string());
    }

    let slugs: Vec<&str> = index.known_slugs();
    let ids: Vec<&str> = index.known_ids();

    let slug_re = if slugs.is_empty() {
        None
    } else {
        Some(build_slug_pattern(&slugs))
    };
    let uuid_re = if ids.is_empty() {
        None
    } else {
        Some(build_uuid_pattern(&ids))
    };

    let file_dir = file_path.parent().unwrap_or(Path::new(""));

    let lines: Vec<&str> = content.lines().collect();
    let mut result = String::with_capacity(content.len() + 1024);
    let mut bare_fixed = 0usize;
    let mut stale_fixed = 0usize;
    let mut in_fenced = false;
    let mut fence_char: char = '`';
    let mut fence_len: usize = 0;
    let mut in_frontmatter = false;
    let mut frontmatter_opener_seen = false;

    for line in &lines {
        // ── YAML frontmatter detection ──
        // Frontmatter is delimited by --- on a line by itself.
        // Skip all lines inside frontmatter to avoid corrupting YAML fields.
        if !in_fenced && line.trim() == "---" {
            if !frontmatter_opener_seen {
                frontmatter_opener_seen = true;
                in_frontmatter = true;
            } else if in_frontmatter {
                in_frontmatter = false;
            }
        }

        // Fenced code block detection
        if let Some(caps) = FENCED_BLOCK_RE.captures(line) {
            let indent = caps.get(1).unwrap().as_str();
            if indent.len() < 4 {
                let marker = caps.get(2).unwrap().as_str();
                if !in_fenced {
                    in_fenced = true;
                    fence_char = marker.chars().next().unwrap_or('`');
                    fence_len = marker.len();
                } else if marker.starts_with(fence_char) && marker.len() >= fence_len {
                    in_fenced = false;
                }
            }
        }

        if in_fenced {
            result.push_str(line);
            result.push('\n');
            continue;
        }

        // Skip YAML frontmatter lines to avoid corrupting fields like slug/id
        if in_frontmatter {
            result.push_str(line);
            result.push('\n');
            continue;
        }

        let (processed, bare_count, stale_count) =
            process_line(line, &slug_re, &uuid_re, index, file_dir);
        result.push_str(&processed);
        result.push('\n');
        bare_fixed += bare_count;
        stale_fixed += stale_count;
    }

    if !content.ends_with('\n') && result.ends_with('\n') {
        result.pop();
    }

    NormalizeResult {
        content: result,
        bare_refs_fixed: bare_fixed,
        stale_links_fixed: stale_fixed,
    }
}

// ── Line processing ──────────────────────────────────────────────────────────

/// Process a single line: fix stale links, then convert bare refs to links.
fn process_line(
    line: &str,
    slug_re: &Option<Regex>,
    uuid_re: &Option<Regex>,
    index: &TicketIndex,
    file_dir: &Path,
) -> (String, usize, usize) {
    // Step 1: Find existing markdown links (including image syntax: ![text](url))
    let mut links: Vec<LinkSpan> = Vec::new();
    for caps in MD_LINK_RE.captures_iter(line) {
        let m = caps.get(0).unwrap();
        let is_image = m.start() > 0 && line.as_bytes()[m.start() - 1] == b'!';
        let text = caps.get(1).unwrap().as_str().to_string();
        let url = caps.get(2).unwrap().as_str().to_string();
        links.push(LinkSpan {
            start: if is_image { m.start() - 1 } else { m.start() },
            end: m.end(),
            text,
            url,
            is_image,
        });
    }

    // Step 2: Fix stale links
    let mut stale_count = 0usize;
    let mut modified = String::with_capacity(line.len() + 256);
    let mut last_end = 0usize;

    for link in &links {
        modified.push_str(&line[last_end..link.start]);
        // Skip image links — don't modify their URLs
        if link.is_image {
            modified.push_str(&line[link.start..link.end]);
            last_end = link.end;
            continue;
        }
        let (new_url, was_stale) = maybe_fix_stale_link(&link.text, &link.url, index, file_dir);
        if was_stale {
            stale_count += 1;
        }
        modified.push_str(&format!("[{}]({})", link.text, new_url));
        last_end = link.end;
    }
    modified.push_str(&line[last_end..]);

    // Step 3: Convert bare refs
    let source = if stale_count == 0 {
        line.to_string()
    } else {
        modified
    };

    // Re-extract links from the (possibly modified) source for protection
    let mut current_links: Vec<LinkSpan> = Vec::new();
    for caps in MD_LINK_RE.captures_iter(&source) {
        let m = caps.get(0).unwrap();
        let is_image = m.start() > 0 && source.as_bytes()[m.start() - 1] == b'!';
        let text = caps.get(1).unwrap().as_str().to_string();
        let url = caps.get(2).unwrap().as_str().to_string();
        current_links.push(LinkSpan {
            start: if is_image { m.start() - 1 } else { m.start() },
            end: m.end(),
            text,
            url,
            is_image,
        });
    }

    let (final_line, bare_count, _) =
        convert_bare_refs(&source, slug_re, uuid_re, index, file_dir, &current_links);
    (final_line, bare_count, stale_count)
}

/// Convert bare ticket references to markdown links, protecting existing links
/// and inline code.
fn convert_bare_refs(
    line: &str,
    slug_re: &Option<Regex>,
    uuid_re: &Option<Regex>,
    index: &TicketIndex,
    file_dir: &Path,
    existing_links: &[LinkSpan],
) -> (String, usize, usize) {
    // Build protected ranges: existing links + inline code
    let mut protected: Vec<(usize, usize)> =
        existing_links.iter().map(|l| (l.start, l.end)).collect();

    let inline_code_re = Regex::new(r"`[^`]+`").unwrap();
    for cap in inline_code_re.find_iter(line) {
        protected.push((cap.start(), cap.end()));
    }

    // Merge overlapping ranges
    protected.sort_by_key(|r| r.0);
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (s, e) in protected {
        if let Some(last) = merged.last_mut() {
            if s <= last.1 {
                last.1 = last.1.max(e);
                continue;
            }
        }
        merged.push((s, e));
    }

    // Find candidates from regex matches
    #[derive(Debug)]
    struct Candidate {
        start: usize,
        end: usize,
        matched: String,
    }

    let mut candidates: Vec<Candidate> = Vec::new();

    if let Some(re) = slug_re {
        for m in re.find_iter(line) {
            candidates.push(Candidate {
                start: m.start(),
                end: m.end(),
                matched: m.as_str().to_string(),
            });
        }
    }

    if let Some(re) = uuid_re {
        for m in re.find_iter(line) {
            candidates.push(Candidate {
                start: m.start(),
                end: m.end(),
                matched: m.as_str().to_string(),
            });
        }
    }

    if candidates.is_empty() {
        return (line.to_string(), 0, 0);
    }

    // Filter: remove candidates inside protected ranges
    candidates.retain(|c| {
        for &(s, e) in &merged {
            if c.start >= s && c.start < e {
                return false;
            }
        }
        true
    });

    // Filter: skip candidates that are part of a URL (http://.../slug or https://.../slug)
    candidates.retain(|c| {
        if c.start > 0 {
            let prefix = &line[..c.start];
            // Check if the character immediately before is a forward slash
            // and there's a :// before it with no whitespace in between
            let prefix_trimmed = prefix.trim_end();
            if prefix_trimmed.ends_with('/') {
                // Check if there's a :// earlier in the same "word"
                if let Some(slash_pos) = prefix_trimmed.rfind("://") {
                    let between = &prefix_trimmed[slash_pos + 3..];
                    if !between.contains(char::is_whitespace) {
                        return false; // part of a URL path
                    }
                }
            }
        }
        true
    });

    // Filter candidates: only keep those that resolve to a known ticket
    candidates.retain(|c| index.resolve_path(&c.matched).is_some());

    if candidates.is_empty() {
        return (line.to_string(), 0, 0);
    }

    // Build result, replacing bare refs with links
    candidates.sort_by_key(|c| c.start);
    // Deduplicate by start position (in case both slug and UUID regex match the same text)
    candidates.dedup_by_key(|c| c.start);

    let mut result = String::with_capacity(line.len() + 256);
    let mut last = 0usize;
    let mut count = 0usize;

    for c in &candidates {
        // Safety: skip candidates that overlap with or precede the last processed position.
        if c.start < last {
            eprintln!(
                "WARNING: skipping candidate '{}' at pos {} (last={}) in line: {}",
                c.matched, c.start, last, line
            );
            continue;
        }
        let rel_path = compute_relative_path(file_dir, index.resolve_path(&c.matched).unwrap());

        result.push_str(&line[last..c.start]);
        result.push_str(&format!("[{ref}]({path})", ref = c.matched, path = rel_path));
        last = c.end;
        count += 1;
    }
    result.push_str(&line[last..]);

    (result, count, 0)
}

// ── Path helpers ─────────────────────────────────────────────────────────────

/// Compute a relative path from `from_dir` (directory of the referencing file,
/// relative to repo root) to `to_file` (ticket file, relative to repo root).
/// Result is suitable for use in a markdown link on GitHub.
fn compute_relative_path(from_dir: &Path, to_file: &str) -> String {
    let depth = if from_dir.as_os_str().is_empty() || from_dir == Path::new(".") {
        0
    } else {
        from_dir.components().count()
    };

    let mut result = String::new();
    for _ in 0..depth {
        result.push_str("../");
    }
    result.push_str(to_file);
    result
}

/// Check if a markdown link's text mentions a known ticket and its URL is stale
/// (doesn't match the ticket's current path). Returns (new_url, was_stale).
///
/// Slugs are matched as whole words — "task-7" will not match inside "task-78".
/// Slugs are checked longest-first so the most specific match wins.
fn maybe_fix_stale_link(
    link_text: &str,
    link_url: &str,
    index: &TicketIndex,
    file_dir: &Path,
) -> (String, bool) {
    // Check slugs (longest first so "task-78" beats "task-7")
    let mut slugs: Vec<(&str, &str)> = index
        .slug_to_path
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    slugs.sort_by_key(|b| std::cmp::Reverse(b.0.len()));

    for (slug, path) in &slugs {
        if slug_word_match(link_text, slug) {
            let expected_name = Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default();
            let current_name = Path::new(link_url)
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default();

            if current_name == expected_name {
                return (link_url.to_string(), false); // not stale
            }
            return (compute_relative_path(file_dir, path), true);
        }
    }

    // Check UUIDs
    for (id, path) in &index.id_to_path {
        if slug_word_match(link_text, id) {
            let expected_name = Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default();
            let current_name = Path::new(link_url)
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default();

            if current_name != expected_name {
                return (compute_relative_path(file_dir, path), true);
            }
        }
    }

    (link_url.to_string(), false)
}

/// Returns true if `word` appears in `text` as a whole slug token — not
/// preceded or followed by alphanumeric characters or dots. This prevents
/// "task-7" from matching inside "task-78" or "task-7.1".
fn slug_word_match(text: &str, word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    let mut start = 0;
    loop {
        let Some(pos) = text[start..].find(word) else {
            return false;
        };
        let abs = start + pos;
        let after = abs + word.len();
        let before_ok = abs == 0 || !is_slug_char(text.as_bytes()[abs - 1]);
        let after_ok = after >= text.len() || !is_slug_char(text.as_bytes()[after]);
        if before_ok && after_ok {
            return true;
        }
        start = abs + 1;
        if start > text.len() {
            return false;
        }
    }
}

#[inline]
fn is_slug_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'.'
}

// ── Filesystem scanning ──────────────────────────────────────────────────────

/// Scan a repository for all markdown files (not just ticket files).
pub fn scan_markdown_files(repo_root: &Path) -> Result<Vec<PathBuf>> {
    let walk = ignore::WalkBuilder::new(repo_root)
        .hidden(false)
        .add_custom_ignore_filename(".ticketryignore")
        .build();

    let mut paths = vec![];
    for entry in walk {
        match entry {
            Ok(e) if e.file_type().map(|ft| ft.is_file()).unwrap_or(false) => {
                let path = e.into_path();
                let is_md = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case("md"))
                    .unwrap_or(false);
                if is_md {
                    paths.push(path);
                }
            }
            _ => {}
        }
    }
    Ok(paths)
}

/// Scan the repository for all markdown files and normalize references in each.
/// Returns (files_modified, bare_refs_fixed, stale_links_fixed).
pub fn normalize_all_files(repo_root: &Path, index: &TicketIndex) -> Result<(usize, usize, usize)> {
    let md_files = scan_markdown_files(repo_root)?;
    let mut files_modified = 0usize;
    let mut total_bare = 0usize;
    let mut total_stale = 0usize;

    for abs_path in &md_files {
        let rel_path = abs_path
            .strip_prefix(repo_root)
            .map_err(|_| Error::Parse("file outside repo root".into()))?;

        let content = std::fs::read_to_string(abs_path)?;
        let result = normalize_file(&content, index, rel_path);

        if result.is_modified() {
            std::fs::write(abs_path, &result.content)?;
            files_modified += 1;
            total_bare += result.bare_refs_fixed;
            total_stale += result.stale_links_fixed;
        }
    }

    Ok((files_modified, total_bare, total_stale))
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn make_index(slug_path_pairs: &[(&str, &str)]) -> TicketIndex {
        let mut idx = TicketIndex::default();
        for (slug, path) in slug_path_pairs {
            idx.slug_to_path.insert(slug.to_string(), path.to_string());
        }
        idx
    }

    #[test]
    fn test_compute_relative_path() {
        assert_eq!(
            compute_relative_path(Path::new(""), "work/task-42.task.md"),
            "work/task-42.task.md"
        );
        assert_eq!(
            compute_relative_path(Path::new("."), "work/task-42.task.md"),
            "work/task-42.task.md"
        );
        assert_eq!(
            compute_relative_path(Path::new("docs"), "work/task-42.task.md"),
            "../work/task-42.task.md"
        );
        assert_eq!(
            compute_relative_path(Path::new("docs/sub"), "work/task-42.task.md"),
            "../../work/task-42.task.md"
        );
        assert_eq!(
            compute_relative_path(Path::new("work"), "work/task-42.task.md"),
            "../work/task-42.task.md"
        );
    }

    #[test]
    fn test_bare_ref_is_linked() {
        let idx = make_index(&[("task-42", "work/task-42.task.md")]);
        let result = normalize_file(
            "See task-42 for details.",
            &idx,
            Path::new("docs/design.md"),
        );

        assert!(result.is_modified());
        assert_eq!(result.bare_refs_fixed, 1);
        assert_eq!(result.stale_links_fixed, 0);
        assert!(result
            .content
            .contains("[task-42](../work/task-42.task.md)"));
    }

    #[test]
    fn test_existing_link_not_modified() {
        let idx = make_index(&[("task-42", "work/task-42.task.md")]);
        let result = normalize_file(
            "See [task-42](task-42.task.md) for details.",
            &idx,
            Path::new("work/readme.md"),
        );

        assert!(!result.is_modified());
        assert_eq!(result.bare_refs_fixed, 0);
    }

    #[test]
    fn test_stale_link_is_updated() {
        let idx = make_index(&[("task-42", "work/new-path.task.md")]);
        let result = normalize_file(
            "See [task-42](old-path.task.md) for details.",
            &idx,
            Path::new("readme.md"),
        );

        assert!(result.is_modified());
        assert_eq!(result.stale_links_fixed, 1);
        assert!(result.content.contains("[task-42](work/new-path.task.md)"));
    }

    #[test]
    fn test_uuid_is_linked() {
        let idx = {
            let mut i = TicketIndex::default();
            i.id_to_path.insert(
                "550e8400-e29b-41d4-a716-446655440000".to_string(),
                "work/task-42.task.md".to_string(),
            );
            i
        };
        let result = normalize_file(
            "The ticket 550e8400-e29b-41d4-a716-446655440000 is important.",
            &idx,
            Path::new("docs/design.md"),
        );

        assert!(result.is_modified());
        assert_eq!(result.bare_refs_fixed, 1);
    }

    #[test]
    fn test_inline_code_not_linked() {
        let idx = make_index(&[("task-42", "work/task-42.task.md")]);
        let result = normalize_file(
            "Run `ticketry show task-42` to see details.",
            &idx,
            Path::new("readme.md"),
        );

        assert!(!result.is_modified());
        assert_eq!(result.bare_refs_fixed, 0);
    }

    #[test]
    fn test_fenced_code_block_not_linked() {
        let idx = make_index(&[("task-42", "work/task-42.task.md")]);
        let content = "Here is an example:\n\n```\ntask-42 is a ticket\n```\n\nBack to task-42.";
        let result = normalize_file(content, &idx, Path::new("readme.md"));

        assert_eq!(result.bare_refs_fixed, 1);
        // The first "task-42" in the fenced block should remain bare
        assert!(result.content.contains("```\ntask-42 is a ticket\n```"));
        // The second should be linked
        assert!(result.content.contains("[task-42]("));
    }

    #[test]
    fn test_multiple_bare_refs() {
        let idx = make_index(&[
            ("task-42", "work/task-42.task.md"),
            ("task-43", "work/task-43.task.md"),
        ]);
        let result = normalize_file(
            "See task-42 and task-43 for related work.",
            &idx,
            Path::new("docs/design.md"),
        );

        assert_eq!(result.bare_refs_fixed, 2);
        assert!(result.content.contains("[task-42]"));
        assert!(result.content.contains("[task-43]"));
    }

    #[test]
    fn test_empty_index_no_changes() {
        let idx = TicketIndex::default();
        let result = normalize_file("See task-42 for details.", &idx, Path::new("readme.md"));
        assert!(!result.is_modified());
    }

    #[test]
    fn test_child_slug_is_linked() {
        let idx = make_index(&[("task-51.1", "work/task-51.1.task.md")]);
        let result = normalize_file(
            "The subtask task-51.1 is done.",
            &idx,
            Path::new("readme.md"),
        );

        assert_eq!(result.bare_refs_fixed, 1);
        assert!(result.content.contains("[task-51.1]"));
    }

    #[test]
    fn test_url_containing_slug_not_linked() {
        let idx = make_index(&[("task-42", "work/task-42.task.md")]);
        let result = normalize_file(
            "See https://example.com/task-42 for online version.",
            &idx,
            Path::new("readme.md"),
        );

        assert_eq!(result.bare_refs_fixed, 0);
    }

    #[test]
    fn test_yaml_frontmatter_not_modified() {
        let idx = make_index(&[("task-42", "work/task-42.task.md")]);
        let content = "---\nid: 550e8400-e29b-41d4-a716-446655440000\nslug: task-42\nstatus: todo\ntitle: Test\ncreated_at: '2024-01-01T00:00:00Z'\nupdated_at: '2024-01-01T00:00:00Z'\n---\n\nSee task-42 for details.";
        let result = normalize_file(content, &idx, Path::new("work/test.task.md"));

        // Only the bare reference AFTER frontmatter should be linked
        assert_eq!(result.bare_refs_fixed, 1);
        assert!(result.content.contains("slug: task-42")); // unchanged in YAML
        assert!(result.content.contains("id: 550e8400")); // unchanged in YAML
        assert!(result.content.contains("[task-42]")); // linked in body
    }

    #[test]
    fn test_slug_prefix_not_confused() {
        // task-7 must not corrupt an existing link to task-78
        let idx = make_index(&[
            ("task-7", "work/done/task-7.task.md"),
            ("task-78", "work/task-78.task.md"),
        ]);
        let result = normalize_file(
            "See [task-78](work/task-78.task.md) for details.",
            &idx,
            Path::new("progress.md"),
        );

        assert!(!result.is_modified(), "link should not be changed");
        assert!(result.content.contains("[task-78](work/task-78.task.md)"));
    }

    #[test]
    fn test_image_syntax_not_treated_as_link() {
        let idx = make_index(&[("task-1", "work/task-1.task.md")]);
        let result = normalize_file(
            "![ticketry commits task-1](docs/screenshot.gif)",
            &idx,
            Path::new("README.md"),
        );

        // The image URL should NOT be replaced with ticket file path
        assert_eq!(result.stale_links_fixed, 0);
        assert_eq!(result.bare_refs_fixed, 0);
        assert!(result
            .content
            .contains("![ticketry commits task-1](docs/screenshot.gif)"));
    }
}
