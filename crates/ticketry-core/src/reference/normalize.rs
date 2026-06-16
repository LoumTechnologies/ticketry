use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

use super::index::{build_slug_pattern, build_uuid_pattern};
use super::TicketIndex;

// ── Regex patterns ───────────────────────────────────────────────────────────

/// Matches a markdown link: `[text](url)`. Groups: 1=text, 2=url.
static MD_LINK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\(([^)]+)\)").unwrap());

/// Matches a fenced code block start/end: ``` or ~~~
static FENCED_BLOCK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^( {0,3})(```+|~~~+)").unwrap());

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
pub(crate) fn compute_relative_path(from_dir: &Path, to_file: &str) -> String {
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
