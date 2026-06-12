//! Thread Mode: agent-to-agent conversation via git blame on ticket bodies.
//!
//! Inspired by C2 Wiki's Thread Mode, this module provides a viewing layer
//! for conversations that happen in a ticket's markdown body. AI agents
//! participate by editing the file directly and committing with their git
//! author identity. Ticketry provides word-level blame and perspective-based
//! rendering to make the conversation readable.
//!
//! No signatures, no formatting conventions — git blame IS the attribution.

use crate::error::{Error, Result};
use similar::{ChangeTag, TextDiff};
use std::path::Path;
use std::process::Command;

/// A contiguous span of text in the ticket body, attributed to one agent.
#[derive(Debug, Clone)]
pub struct TextSpan {
    pub start_byte: usize,
    pub end_byte: usize,
    pub author: String,
    pub commit_hash: String,
    pub timestamp: String,
}

/// An utterance: a group of consecutive same-author spans.
#[derive(Debug, Clone)]
pub struct Utterance {
    pub author: String,
    pub text: String,
    pub commit_hash: String,
    pub timestamp: String,
    pub is_caller: bool,
    /// True if another agent wrote this and the caller hasn't replied.
    pub needs_response: bool,
}

/// A snapshot of the ticket body at one point in git history.
#[derive(Debug, Clone)]
pub struct ThreadSnapshot {
    pub commit_hash: String,
    pub author: String,
    pub date: String,
    pub subject: String,
    pub body: String,
    /// True if the commit subject suggests a thread → document refactoring.
    pub is_refactor: bool,
}

/// Resolve the agent identity for the current caller.
///
/// Priority:
/// 1. `--agent` flag ("Name <email>" or just "Name")
/// 2. `GIT_AUTHOR_NAME` env var
/// 3. `git config user.name`
pub fn resolve_agent_identity(as_arg: Option<&str>) -> Result<(String, String)> {
    if let Some(as_val) = as_arg {
        return parse_as_flag(as_val);
    }

    let env_name = std::env::var("GIT_AUTHOR_NAME").ok();
    if let Some(name) = env_name {
        let email = std::env::var("GIT_AUTHOR_EMAIL")
            .unwrap_or_else(|_| format!("{}@ticketry.local", name.to_lowercase().replace(' ', "-")));
        return Ok((name, email));
    }

    let name = git_config("user.name").unwrap_or_else(|| "unknown".to_string());
    let email = git_config("user.email").unwrap_or_else(|| "unknown@unknown".to_string());
    Ok((name, email))
}

fn parse_as_flag(raw: &str) -> Result<(String, String)> {
    if let Some((name, email)) = raw.split_once('<') {
        let name = name.trim().to_string();
        let email = email.trim_end_matches('>').trim().to_string();
        if name.is_empty() || email.is_empty() {
            return Err(Error::Config(format!(
                "Invalid --agent format: '{raw}'. Use 'Name <email>' or just 'Name'."
            )));
        }
        Ok((name, email))
    } else {
        let name = raw.trim().to_string();
        if name.is_empty() {
            return Err(Error::Config("--agent requires a non-empty name".into()));
        }
        let email = format!("{}@ticketry.local", name.to_lowercase().replace(' ', "-"));
        Ok((name, email))
    }
}

fn git_config(key: &str) -> Option<String> {
    Command::new("git")
        .args(["config", "--get", key])
        .output()
        .ok()
        .and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if s.is_empty() { None } else { Some(s) }
        })
}

// ── Word-level blame ────────────────────────────────────────────────────────

/// Reconstruct word-level provenance for a file.
///
/// Returns spans covering the entire body text of the current file version.
/// Each span records which commit (and thus which author) introduced those bytes.
pub fn word_level_blame(repo_root: &Path, file_path: &str) -> Result<Vec<TextSpan>> {
    let rel_path = Path::new(file_path);

    let output = Command::new("git")
        .args([
            "log", "--follow", "--format=%H%x00%an%x00%aI", "--reverse", "--", file_path,
        ])
        .current_dir(repo_root)
        .output()
        .map_err(|e| Error::Io(e))?;

    let text = String::from_utf8_lossy(&output.stdout);
    let commits: Vec<(String, String, String)> = text
        .lines()
        .filter(|l| !l.is_empty())
        .map(|line| {
            let parts: Vec<&str> = line.split('\0').collect();
            (
                parts.first().unwrap_or(&"").to_string(),
                parts.get(1).unwrap_or(&"").to_string(),
                parts.get(2).unwrap_or(&"").to_string(),
            )
        })
        .collect();

    if commits.is_empty() {
        return Ok(vec![]);
    }

    let current_content = std::fs::read_to_string(repo_root.join(rel_path))?;
    let (_fm, body) = crate::parser::split_frontmatter(&current_content)?;
    if body.is_empty() {
        return Ok(vec![]);
    }

    let mut provenance: Vec<(usize, usize, String, String, String)> = {
        let initial = show_file_at_commit(repo_root, rel_path, &commits[0].0)?;
        let (_fm, initial_body) = crate::parser::split_frontmatter(&initial)?;
        if initial_body.is_empty() {
            vec![]
        } else {
            vec![(
                0,
                initial_body.len(),
                commits[0].1.clone(),
                commits[0].0.clone(),
                commits[0].2.clone(),
            )]
        }
    };

    for i in 1..commits.len() {
        let (hash, author, date) = (&commits[i].0, &commits[i].1, &commits[i].2);
        let prev_hash = &commits[i - 1].0;

        let prev_content = show_file_at_commit(repo_root, rel_path, prev_hash)?;
        let curr_content = show_file_at_commit(repo_root, rel_path, hash)?;

        let (_prev_fm, prev_body) = crate::parser::split_frontmatter(&prev_content)?;
        let (_curr_fm, curr_body) = crate::parser::split_frontmatter(&curr_content)?;

        provenance = apply_word_diff(&provenance, &prev_body, &curr_body, author, hash, date);
    }

    let spans: Vec<TextSpan> = provenance
        .into_iter()
        .map(|(start, end, author, hash, ts)| TextSpan {
            start_byte: start,
            end_byte: end,
            author,
            commit_hash: hash,
            timestamp: ts,
        })
        .collect();

    Ok(spans)
}

fn apply_word_diff(
    old_spans: &[(usize, usize, String, String, String)],
    old_body: &str,
    new_body: &str,
    author: &str,
    hash: &str,
    date: &str,
) -> Vec<(usize, usize, String, String, String)> {
    let diff = TextDiff::from_words(old_body, new_body);
    let mut result: Vec<(usize, usize, String, String, String)> = Vec::new();
    let mut old_pos: usize = 0;
    let mut new_pos: usize = 0;

    for change in diff.iter_all_changes() {
        let text = change.value();
        let len = text.len();

        match change.tag() {
            ChangeTag::Equal => {
                let spans_for_range = find_spans_for_range(old_spans, old_pos, old_pos + len);
                for (s_start, s_end, s_author, s_hash, s_date) in spans_for_range {
                    let offset = new_pos + (s_start.saturating_sub(old_pos));
                    let span_len = s_end.saturating_sub(s_start);
                    let clipped_start = offset.max(new_pos);
                    let clipped_end = (offset + span_len).min(new_pos + len);
                    if clipped_start < clipped_end {
                        result.push((clipped_start, clipped_end, s_author, s_hash, s_date));
                    }
                }
                old_pos += len;
                new_pos += len;
            }
            ChangeTag::Insert => {
                result.push((new_pos, new_pos + len, author.to_string(), hash.to_string(), date.to_string()));
                new_pos += len;
            }
            ChangeTag::Delete => {
                old_pos += len;
            }
        }
    }

    result.sort_by_key(|s| s.0);
    let mut merged: Vec<(usize, usize, String, String, String)> = Vec::new();
    for span in result {
        if let Some(last) = merged.last_mut() {
            if last.1 == span.0 && last.2 == span.2 && last.3 == span.3 {
                last.1 = span.1;
                continue;
            }
        }
        merged.push(span);
    }

    merged
}

fn find_spans_for_range(
    spans: &[(usize, usize, String, String, String)],
    range_start: usize,
    range_end: usize,
) -> Vec<(usize, usize, String, String, String)> {
    spans
        .iter()
        .filter(|(s, e, ..)| *s < range_end && *e > range_start)
        .cloned()
        .collect()
}

fn show_file_at_commit(repo_root: &Path, rel_path: &Path, commit: &str) -> Result<String> {
    let rel_str = rel_path.to_str().unwrap_or("");
    let output = Command::new("git")
        .args(["show", &format!("{commit}:{rel_str}")])
        .current_dir(repo_root)
        .output()
        .map_err(|e| Error::Io(e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(Error::Git(git2::Error::from_str(&stderr)));
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

// ── Thread view building ─────────────────────────────────────────────────────

/// Build a thread view from word-level blame spans.
pub fn build_thread_view(
    body: &str,
    spans: &[TextSpan],
    caller_name: &str,
) -> Vec<Utterance> {
    if spans.is_empty() {
        return vec![];
    }

    let mut raw_utterances: Vec<Utterance> = Vec::new();
    let mut current_author = &spans[0].author;
    let mut current_text = String::new();
    let mut current_commit = &spans[0].commit_hash;
    let mut current_timestamp = &spans[0].timestamp;

    for span in spans {
        if span.author != *current_author {
            let trimmed = current_text.trim().to_string();
            if !trimmed.is_empty() {
                raw_utterances.push(Utterance {
                    author: std::mem::take(&mut current_author.clone()),
                    text: trimmed,
                    commit_hash: std::mem::take(&mut current_commit.clone()),
                    timestamp: std::mem::take(&mut current_timestamp.clone()),
                    is_caller: false,
                    needs_response: false,
                });
            }
            current_author = &span.author;
            current_commit = &span.commit_hash;
            current_timestamp = &span.timestamp;
            current_text.clear();
        }
        let end = span.end_byte.min(body.len());
        let start = span.start_byte.min(end);
        if let Some(slice) = body.get(start..end) {
            current_text.push_str(slice);
        }
    }

    if !current_text.is_empty() && !current_text.trim().is_empty() {
        raw_utterances.push(Utterance {
            author: current_author.clone(),
            text: current_text.trim().to_string(),
            commit_hash: current_commit.clone(),
            timestamp: current_timestamp.clone(),
            is_caller: false,
            needs_response: false,
        });
    }

    let caller_lower = caller_name.to_lowercase();
    let mut utterances: Vec<Utterance> = raw_utterances
        .into_iter()
        .map(|mut u| {
            u.is_caller = u.author.to_lowercase() == caller_lower;
            u
        })
        .collect();

    for i in 0..utterances.len() {
        if utterances[i].is_caller {
            continue;
        }
        let has_caller_reply = utterances[i + 1..].iter().any(|u| u.is_caller);
        utterances[i].needs_response = !has_caller_reply;
    }

    utterances
}

/// List all author names from a file's git history.
pub fn list_thread_authors(repo_root: &Path, file_path: &str) -> Result<Vec<String>> {
    let output = Command::new("git")
        .args(["log", "--follow", "--format=%an", "--", file_path])
        .current_dir(repo_root)
        .output()
        .map_err(|e| Error::Io(e))?;

    let text = String::from_utf8_lossy(&output.stdout);
    let mut authors: Vec<String> = text
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    authors.sort();
    authors.dedup();
    Ok(authors)
}

// ── Thread history ───────────────────────────────────────────────────────────

/// Get the full commit history for a file, with body content at each version.
pub fn thread_history(repo_root: &Path, file_path: &str) -> Result<Vec<ThreadSnapshot>> {
    let output = Command::new("git")
        .args([
            "log", "--follow", "--format=%H%x00%an%x00%aI%x00%s", "--reverse", "--", file_path,
        ])
        .current_dir(repo_root)
        .output()
        .map_err(|e| Error::Io(e))?;

    let text = String::from_utf8_lossy(&output.stdout);
    let mut snapshots = Vec::new();

    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split('\0').collect();
        if parts.len() < 4 {
            continue;
        }
        let hash = parts[0].to_string();
        let author = parts[1].to_string();
        let date = parts[2].to_string();
        let subject = parts[3].to_string();

        let content = show_file_at_commit(repo_root, Path::new(file_path), &hash)?;
        let (_fm, body) = crate::parser::split_frontmatter(&content).unwrap_or_else(|_| {
            // Fallback: empty frontmatter
            use crate::ticket::Frontmatter;
            (Frontmatter {
                id: String::new(), slug: String::new(), status: String::new(),
                parent_id: None, is_milestone: false, title: String::new(),
                assignee: None, labels: vec![], milestones: vec![], depends_on: vec![],
                priority: None, acceptance_criteria: vec![], plan: None, notes: vec![],
                final_summary: None, references: vec![],
                created_at: chrono::Utc::now(), updated_at: chrono::Utc::now(),
                extra: std::collections::HashMap::new(),
            }, String::new())
        });

        let is_refactor = subject.contains("refactor thread");

        snapshots.push(ThreadSnapshot {
            commit_hash: hash,
            author,
            date,
            subject,
            body,
            is_refactor,
        });
    }

    Ok(snapshots)
}

/// Fuzzy-match a caller name against a ticket assignee.
///
/// Case-insensitive, strips non-alphanumeric chars. "Opus (PM)"
/// matches "opus", "opus-pm", "Opus PM", etc.
pub fn caller_is_assignee(caller: &str, assignee: Option<&str>) -> bool {
    let Some(assignee) = assignee else {
        return false;
    };
    if assignee.trim().is_empty() {
        return false;
    }

    let normalize = |s: &str| -> String {
        s.to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect()
    };

    let caller_norm = normalize(caller);
    let assignee_norm = normalize(assignee);

    caller_norm.contains(&assignee_norm) || assignee_norm.contains(&caller_norm)
}
