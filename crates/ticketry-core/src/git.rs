use git2::{BranchType, Repository};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

/// A single git commit that matched a ticket search term.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitMatch {
    /// Full commit hash
    pub hash: String,
    /// Abbreviated commit hash
    pub short_hash: String,
    /// Author name
    pub author: String,
    /// Commit date (ISO 8601)
    pub date: String,
    /// Branch/tag refs pointing at this commit (e.g. "HEAD -> main, origin/main")
    pub refs: String,
    /// Commit subject line
    pub subject: String,
    /// Which search term matched in the commit message
    pub matched_term: String,
}

pub fn find_repo_root(start: &Path) -> Result<PathBuf> {
    let repo = Repository::discover(start)?;
    repo.workdir()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| Error::Git(git2::Error::from_str("Repository has no working directory")))
}

/// Resolve the real git directory for `repo_root`, i.e. the directory that
/// holds `HEAD`, `FETCH_HEAD`, refs, etc.
///
/// In a normal checkout this is `repo_root/.git`, but in a linked worktree
/// `.git` is a *file* containing `gitdir: /path/to/main/.git/worktrees/name`,
/// so callers must not hardcode `repo_root.join(".git")`.
pub fn git_dir(repo_root: &Path) -> Result<PathBuf> {
    let repo = Repository::open(repo_root)?;
    Ok(repo.path().to_path_buf())
}

pub fn current_branch(repo_root: &Path) -> Result<String> {
    let repo = Repository::open(repo_root)?;
    let result = repo.head();
    match result {
        Ok(head) => Ok(head.shorthand().unwrap_or("HEAD").to_string()),
        Err(e) if e.code() == git2::ErrorCode::UnbornBranch => {
            // New repo with no commits: read the symbolic HEAD target.
            // Resolve the real gitdir (not repo_root/.git) so this also
            // works from a linked worktree, where .git is a file.
            let content = git_dir(repo_root)
                .ok()
                .and_then(|dir| std::fs::read_to_string(dir.join("HEAD")).ok())
                .unwrap_or_default();
            let branch = content
                .trim()
                .strip_prefix("ref: refs/heads/")
                .unwrap_or("main")
                .to_string();
            Ok(branch)
        }
        Err(e) => Err(e.into()),
    }
}

pub fn list_local_branches(repo_root: &Path) -> Result<Vec<String>> {
    let repo = Repository::open(repo_root)?;
    let branches = repo.branches(Some(BranchType::Local))?;
    let mut names = vec![];
    for branch in branches {
        let (branch, _) = branch?;
        if let Some(name) = branch.name()? {
            names.push(name.to_string());
        }
    }
    Ok(names)
}

/// Return the commit OID at the tip of a local branch, as a hex string.
/// Returns `None` if the branch does not exist or has no commit.
///
/// Used as a cache key for incremental indexing: if a branch's tip is
/// unchanged since the last index, its tickets need not be re-read.
pub fn branch_tip(repo_root: &Path, branch_name: &str) -> Result<Option<String>> {
    let repo = Repository::open(repo_root)?;
    let branch = match repo.find_branch(branch_name, BranchType::Local) {
        Ok(b) => b,
        Err(_) => return Ok(None),
    };
    let tip = match branch.get().peel_to_commit() {
        Ok(commit) => Some(commit.id().to_string()),
        Err(_) => None,
    };
    Ok(tip)
}

/// Returns true if `ancestor_oid` is an ancestor of (or equal to) `descendant_oid`.
///
/// Used to distinguish stale branch refs (fully merged, sitting underneath
/// current history) from branches that hold genuinely divergent work.
pub fn is_ancestor(repo_root: &Path, ancestor_oid: &str, descendant_oid: &str) -> Result<bool> {
    if ancestor_oid == descendant_oid {
        return Ok(true);
    }
    let repo = Repository::open(repo_root)?;
    let ancestor = git2::Oid::from_str(ancestor_oid)?;
    let descendant = git2::Oid::from_str(descendant_oid)?;
    Ok(repo.graph_descendant_of(descendant, ancestor)?)
}

/// Returns true when `branch_name` should be ignored from the perspective of
/// `current_branch` because it is missing locally or its tip is already
/// contained in the current branch history.
pub fn is_stale_or_missing_branch(
    repo_root: &Path,
    branch_name: &str,
    current_branch: &str,
) -> Result<bool> {
    if branch_name == current_branch {
        return Ok(false);
    }

    let Some(current_tip) = branch_tip(repo_root, current_branch)? else {
        return Ok(false);
    };
    let Some(branch_tip) = branch_tip(repo_root, branch_name)? else {
        return Ok(true);
    };

    is_ancestor(repo_root, &branch_tip, &current_tip)
}

/// Retain tickets from the current branch and from live foreign branches.
/// Fully merged branch refs and deleted branches are ignored.
pub fn retain_live_branch_tickets(
    tickets: &mut Vec<crate::Ticket>,
    repo_root: &Path,
    current_branch: &str,
) {
    let mut cache: HashMap<String, bool> = HashMap::new();
    tickets.retain(|ticket| {
        if ticket.branch == current_branch {
            return true;
        }
        if let Some(stale) = cache.get(&ticket.branch) {
            return !stale;
        }
        let stale =
            is_stale_or_missing_branch(repo_root, &ticket.branch, current_branch).unwrap_or(false);
        cache.insert(ticket.branch.clone(), stale);
        !stale
    });
}

/// Read a single file by path from a specific branch. Returns `None` if not found.
pub fn read_file_from_branch(
    repo_root: &Path,
    branch_name: &str,
    file_path: &str,
) -> Result<Option<String>> {
    let repo = Repository::open(repo_root)?;
    let branch = match repo.find_branch(branch_name, BranchType::Local) {
        Ok(b) => b,
        Err(_) => return Ok(None),
    };
    let commit = branch.get().peel_to_commit()?;
    let tree = commit.tree()?;

    match tree.get_path(std::path::Path::new(file_path)) {
        Ok(entry) => {
            let obj = entry.to_object(&repo)?;
            if let Some(blob) = obj.as_blob() {
                Ok(std::str::from_utf8(blob.content()).ok().map(str::to_string))
            } else {
                Ok(None)
            }
        }
        Err(_) => Ok(None),
    }
}

/// List all worktrees as `branch -> working_directory` pairs.
/// Worktrees in detached HEAD state are omitted.
pub fn list_worktrees(repo_root: &Path) -> Result<HashMap<String, PathBuf>> {
    let output = std::process::Command::new("git")
        .args(["worktree", "list", "--porcelain"])
        .current_dir(repo_root)
        .output()?;

    let text = std::str::from_utf8(&output.stdout).unwrap_or("");
    let mut result = HashMap::new();
    let mut current_path: Option<PathBuf> = None;
    let mut current_branch: Option<String> = None;

    for line in text.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            if let (Some(p), Some(b)) = (current_path.take(), current_branch.take()) {
                result.insert(b, p);
            }
            current_path = Some(PathBuf::from(path));
            current_branch = None;
        } else if let Some(branch) = line.strip_prefix("branch refs/heads/") {
            current_branch = Some(branch.to_string());
        }
    }
    if let (Some(p), Some(b)) = (current_path, current_branch) {
        result.insert(b, p);
    }

    Ok(result)
}

/// Find the main worktree root (the primary checkout), which is the same for
/// all linked worktrees of the same repository.
pub fn find_main_repo_root(repo_root: &Path) -> Result<PathBuf> {
    let output = std::process::Command::new("git")
        .args(["worktree", "list", "--porcelain"])
        .current_dir(repo_root)
        .output()?;

    let text = std::str::from_utf8(&output.stdout).unwrap_or("");
    for line in text.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            return Ok(PathBuf::from(path));
        }
    }

    // Fallback: the repo_root itself is the main root
    Ok(repo_root.to_path_buf())
}

/// Stage a file and create a git commit in the given repo.
pub fn stage_and_commit(repo_root: &Path, rel_path: &str, message: &str) -> Result<()> {
    let add = std::process::Command::new("git")
        .args(["add", rel_path])
        .current_dir(repo_root)
        .status()?;
    if !add.success() {
        return Err(Error::Git(git2::Error::from_str("git add failed")));
    }
    let commit = std::process::Command::new("git")
        .args(["commit", "-m", message])
        .current_dir(repo_root)
        .status()?;
    if !commit.success() {
        return Err(Error::Git(git2::Error::from_str("git commit failed")));
    }
    Ok(())
}

/// Get the short commit hash and author for the most recent commit touching
/// `file_path` on `branch`, using `--format=%h %an`.
/// Returns `(short_hash, author)`.
pub fn last_commit_info(
    repo_root: &Path,
    branch: &str,
    file_path: &str,
) -> Result<Option<(String, String)>> {
    let output = std::process::Command::new("git")
        .args(["log", "-1", "--format=%h %an", branch, "--", file_path])
        .current_dir(repo_root)
        .output()?;
    let text = std::str::from_utf8(&output.stdout)
        .unwrap_or("")
        .trim()
        .to_string();
    if text.is_empty() {
        return Ok(None);
    }
    let (hash, author) = text.split_once(' ').unwrap_or((&text, "?"));
    Ok(Some((hash.to_string(), author.to_string())))
}

/// Get commit hashes that touched any of the given file paths (relative to repo root).
/// Returns a set of full commit hashes.
pub fn find_file_commit_hashes(
    repo_root: &Path,
    file_paths: &[String],
    max_count: Option<usize>,
) -> Result<std::collections::HashSet<String>> {
    if file_paths.is_empty() {
        return Ok(std::collections::HashSet::new());
    }

    let mut cmd = std::process::Command::new("git");
    cmd.arg("log").arg("--all").arg("--format=%H");

    if let Some(n) = max_count {
        cmd.arg(format!("-n{n}"));
    }

    // Separator + paths
    cmd.arg("--");
    for path in file_paths {
        cmd.arg(path);
    }

    cmd.current_dir(repo_root);
    let output = cmd.output()?;
    let text = String::from_utf8_lossy(&output.stdout);

    let hashes: std::collections::HashSet<String> = text
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| l.trim().to_string())
        .collect();

    Ok(hashes)
}

/// Search git history for commits whose messages contain any of the given
/// search terms (case-insensitive). Returns matches with the specific term
/// that triggered each match.
///
/// Uses `git log --all --grep` with multiple `--grep` flags (git ORs them).
/// Terms are slugs/UUIDs with no special regex chars so basic regex works.
pub fn find_commits_by_terms(
    repo_root: &Path,
    terms: &[String],
    branch: Option<&str>,
    max_count: Option<usize>,
) -> Result<Vec<CommitMatch>> {
    if terms.is_empty() {
        return Ok(vec![]);
    }

    let mut cmd = std::process::Command::new("git");
    cmd.args([
        "log",
        "--all",
        "--format=%H%x00%h%x00%an%x00%aI%x00%d%x00%s",
    ]);

    // Add each term as a separate --grep flag (git ORs multiple greps).
    // Basic regex with ignore-case: slugs/UUIDs contain no special regex chars.
    for term in terms {
        cmd.arg(format!("--grep={term}"));
    }
    cmd.args(["--regexp-ignore-case"]);

    if let Some(b) = branch {
        cmd.arg(b);
    }
    if let Some(n) = max_count {
        cmd.arg(format!("-n{n}"));
    }

    cmd.current_dir(repo_root);
    let output = cmd.output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // No commits matched is not an error — git exits 1 with empty output
        if output.stdout.is_empty() {
            return Ok(vec![]);
        }
        return Err(Error::Git(git2::Error::from_str(&stderr)));
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let mut results = Vec::new();

    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        // Fields are null-delimited: hash\0short\0author\0date\0refs\0subject
        let fields: Vec<&str> = line.split('\0').collect();
        if fields.len() < 6 {
            continue;
        }
        let subject = fields[5];
        let subject_lower = subject.to_lowercase();

        // Find which term matched first
        let matched = terms
            .iter()
            .find(|t| subject_lower.contains(&t.to_lowercase()))
            .cloned()
            .unwrap_or_else(|| "?".to_string());

        // Clean up refs: strip surrounding " (" and ")", remove leading ", "
        let refs_raw = fields[4].trim();
        let refs = refs_raw
            .strip_prefix("(")
            .and_then(|s| s.strip_suffix(")"))
            .unwrap_or(refs_raw)
            .trim()
            .to_string();
        let refs = refs.strip_prefix(", ").unwrap_or(&refs).to_string();

        results.push(CommitMatch {
            hash: fields[0].to_string(),
            short_hash: fields[1].to_string(),
            author: fields[2].to_string(),
            date: fields[3].to_string(),
            refs,
            subject: subject.to_string(),
            matched_term: matched,
        });
    }

    Ok(results)
}

/// Get full commit history with markers indicating which commits matched.
/// Returns `(commit_info, is_match)` pairs for all commits in `--all` log.
/// Matches come from two sources: (1) terms in commit messages, (2) commits
/// that touched the given file paths. The caller can use `is_match` to
/// insert ellipsis between matching clusters.
pub fn find_commits_with_gaps(
    repo_root: &Path,
    terms: &[String],
    file_paths: &[String],
    max_count: Option<usize>,
) -> Result<Vec<(CommitInfo, bool)>> {
    if terms.is_empty() && file_paths.is_empty() {
        return Ok(vec![]);
    }

    // Get all commits first
    let all_commits = get_all_commit_info(repo_root, max_count)?;

    // Build a set of hashes that match from message terms
    let mut matching: std::collections::HashSet<String> = terms
        .iter()
        .flat_map(|term| {
            all_commits
                .iter()
                .filter(move |c| c.subject.to_lowercase().contains(&term.to_lowercase()))
                .map(|c| c.hash.clone())
        })
        .collect();

    // Add commits that touched ticket files
    if !file_paths.is_empty() {
        let file_hashes = find_file_commit_hashes(repo_root, file_paths, max_count)?;
        matching.extend(file_hashes);
    }

    // Tag merge commits as relevant only if ticket-matched commits
    // appear on the side branch they created.
    let mut relevant_merges: std::collections::HashSet<String> = std::collections::HashSet::new();
    for i in 0..all_commits.len() {
        let c = &all_commits[i];
        if !c.is_merge || !c.graph.trim_start().starts_with('*') {
            continue;
        }
        // Look forward (older commits) for ticket matches on a side branch
        for next in all_commits.iter().skip(i + 1) {
            // Stop at the next main-line merge (different branch segment)
            if next.is_merge && next.graph.trim_start().starts_with('*') {
                break;
            }
            // Side-branch commit that matches a ticket?
            if next.graph.contains('|') && matching.contains(&next.hash) {
                relevant_merges.insert(c.hash.clone());
                break;
            }
        }
    }

    // Determine merge status: a commit is "merged" if it was brought to
    // the main line by a relevant merge, or if it's on the main line with
    // no unmerged branch ref pointing to it.
    let mut merge_active = false;
    let main_branch = detect_main_branch(repo_root)?;
    let results: Vec<_> = all_commits
        .into_iter()
        .map(|c| {
            let is_relevant_merge = c.is_merge && relevant_merges.contains(&c.hash);
            if is_relevant_merge {
                merge_active = true;
            }
            let on_side_branch = c.graph.contains('|');
            let merged = if on_side_branch {
                merge_active
            } else {
                // Main-line commit. Only clear merge-active if it's NOT a
                // merge itself — the merge needs to stay active for the
                // side-branch commits that follow it.
                if !c.is_merge {
                    merge_active = false;
                }
                !has_non_main_ref(&c.refs, &main_branch)
            };
            let is_match = is_relevant_merge || matching.contains(&c.hash);
            (c, merged, is_match)
        })
        .collect();

    Ok(results
        .into_iter()
        .map(|(mut c, merged, is_match)| {
            c.merged = merged;
            (c, is_match)
        })
        .collect())
}

/// A commit without match-specific metadata (used for gap-filling).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitInfo {
    /// Graph characters from `git log --graph` (e.g. "*", "| *", "|/").
    /// Empty if `--graph` was not used.
    pub graph: String,
    /// Pure graph lines that precede this commit (e.g. "|\\" for merges).
    /// These are lines git inserts to show branch topology between commits.
    pub pre_graph: Vec<String>,
    pub hash: String,
    pub short_hash: String,
    pub author: String,
    pub date: String,
    pub refs: String,
    /// Whether this is a merge commit (has more than one parent).
    pub is_merge: bool,
    /// Whether this side-branch commit has been merged to the main line
    /// via a relevant merge commit. Always true for main-line commits.
    pub merged: bool,
    pub subject: String,
    /// Full commit message (subject + body), used for detecting
    /// slugs/UUIDs that matched outside the visible subject line.
    pub body: String,
}

/// Detect the main branch (master or main) from local branches.
fn detect_main_branch(repo_root: &Path) -> Result<String> {
    let branches = list_local_branches(repo_root)?;
    if branches.iter().any(|b| b == "master") {
        Ok("master".to_string())
    } else if branches.iter().any(|b| b == "main") {
        Ok("main".to_string())
    } else {
        current_branch(repo_root)
    }
}

/// Check if refs string contains a branch name that is not the main branch,
/// not origin/, and not a tag.
fn has_non_main_ref(refs: &str, main_branch: &str) -> bool {
    for part in refs.split(", ") {
        let branch = part.trim().trim_start_matches("HEAD -> ");
        if branch.is_empty()
            || branch == main_branch
            || branch.starts_with("origin/")
            || branch.starts_with("tag: ")
        {
            continue;
        }
        return true;
    }
    false
}

/// Get all commits in `git log --graph --all` order with basic metadata.
fn get_all_commit_info(repo_root: &Path, max_count: Option<usize>) -> Result<Vec<CommitInfo>> {
    let mut cmd = std::process::Command::new("git");
    // --graph draws branch topology; format fields are null-delimited.
    // Use --COMMIT-- as a stable marker between graph chars and commit data.
    cmd.args([
        "log",
        "--graph",
        "--all",
        "--format=--COMMIT--%x00%H%x00%h%x00%an%x00%aI%x00%d%x00%P%x00%s",
    ]);

    if let Some(n) = max_count {
        cmd.arg(format!("-n{n}"));
    }

    cmd.current_dir(repo_root);
    let output = cmd.output()?;
    let text = String::from_utf8_lossy(&output.stdout);

    let mut results = Vec::new();
    let mut pre_graph: Vec<String> = Vec::new();

    // With --graph, each commit is on its own line (graph chars + format).
    // Pure graph lines (|\, |/, | |) appear between commit lines.
    for line in text.lines() {
        let line = line.trim_end().to_string();
        if line.is_empty() {
            continue;
        }

        if !line.contains("--COMMIT--") {
            // Pure graph line — save for the next commit
            pre_graph.push(line);
            continue;
        }

        // Split on --COMMIT-- to separate graph chars from commit data
        let (graph_part, data_part) = line.split_once("--COMMIT--").unwrap_or(("", ""));

        // Data part starts with \0; strip it
        let data = data_part.strip_prefix('\0').unwrap_or(data_part);
        let fields: Vec<&str> = data.splitn(7, '\0').collect();
        if fields.len() < 6 {
            continue;
        }

        let refs_raw = fields[4].trim();
        let refs = refs_raw
            .strip_prefix("(")
            .and_then(|s| s.strip_suffix(")"))
            .unwrap_or(refs_raw)
            .trim()
            .to_string();
        let refs = refs.strip_prefix(", ").unwrap_or(&refs).to_string();

        // Detect merge: %P contains space if there are multiple parents
        let parents = fields[5];
        let is_merge = parents.contains(' ');

        results.push(CommitInfo {
            graph: graph_part.to_string(),
            pre_graph: std::mem::take(&mut pre_graph),
            hash: fields[0].to_string(),
            short_hash: fields[1].to_string(),
            author: fields[2].to_string(),
            date: fields[3].to_string(),
            refs,
            is_merge,
            merged: true, // set by find_commits_with_gaps later
            subject: fields[6].trim_end_matches('\0').to_string(),
            body: String::new(),
        });
    }

    Ok(results)
}

/// Read all `*.task.md` and `*.milestone.md` files from a specific branch.
/// Returns `(relative_path_from_repo_root, content)` pairs.
pub fn read_ticket_files_from_branch(
    repo_root: &Path,
    branch_name: &str,
) -> Result<Vec<(String, String)>> {
    let repo = Repository::open(repo_root)?;
    let branch = repo
        .find_branch(branch_name, BranchType::Local)
        .map_err(|_| Error::NotFound(format!("Branch: {branch_name}")))?;
    let commit = branch.get().peel_to_commit()?;
    let tree = commit.tree()?;

    let mut files = vec![];
    tree.walk(git2::TreeWalkMode::PreOrder, |root, entry| {
        let full_root = if root.is_empty() {
            String::new()
        } else {
            format!("{}/", root.trim_end_matches('/'))
        };
        // git2 0.21 returns Err (was None) for non-UTF-8 entry names; skip them either way.
        let Ok(name) = entry.name() else {
            return git2::TreeWalkResult::Ok;
        };

        // Skip .git and .ticketry directories
        if name == ".git" || name == ".ticketry" {
            return git2::TreeWalkResult::Skip;
        }

        if !name.ends_with(".task.md")
            && !name.ends_with(".milestone.md")
            && !name.ends_with(".doc.md")
            && !name.ends_with(".decision.md")
        {
            return git2::TreeWalkResult::Ok;
        }

        let full_path = format!("{full_root}{name}");
        if let Ok(obj) = entry.to_object(&repo) {
            if let Some(blob) = obj.as_blob() {
                if let Ok(content) = std::str::from_utf8(blob.content()) {
                    files.push((full_path, content.to_string()));
                }
            }
        }
        git2::TreeWalkResult::Ok
    })?;

    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use tempfile::TempDir;

    fn init_repo(dir: &Path) {
        Command::new("git")
            .args(["init", "-b", "main"])
            .current_dir(dir)
            .output()
            .expect("git init");
        Command::new("git")
            .args(["config", "user.email", "test@example.com"])
            .current_dir(dir)
            .output()
            .expect("git config email");
        Command::new("git")
            .args(["config", "user.name", "Test User"])
            .current_dir(dir)
            .output()
            .expect("git config name");
    }

    fn commit(dir: &Path, message: &str) {
        Command::new("git")
            .args(["add", "-A"])
            .current_dir(dir)
            .output()
            .expect("git add");
        Command::new("git")
            .args(["commit", "-m", message])
            .current_dir(dir)
            .output()
            .expect("git commit");
    }

    #[test]
    fn git_dir_resolves_dot_git_directory_for_normal_repo() {
        let dir = TempDir::new().unwrap();
        init_repo(dir.path());
        std::fs::write(dir.path().join("a.txt"), "1\n").unwrap();
        commit(dir.path(), "initial");

        // git2::Repository::path() returns a canonicalized path with a
        // trailing separator (and on macOS, /tmp is a symlink to
        // /private/tmp) — canonicalize both sides before comparing.
        let resolved = git_dir(dir.path()).unwrap().canonicalize().unwrap();
        let expected = dir.path().join(".git").canonicalize().unwrap();
        assert_eq!(resolved, expected);
    }

    #[test]
    fn current_branch_unborn_fallback_resolves_from_linked_worktree() {
        // Reproduces the task-185 bug: in a linked worktree `.git` is a file
        // (not a directory) pointing at the real gitdir, so reading
        // `repo_root/.git/HEAD` directly fails silently and the unborn-branch
        // fallback wrongly reports "main" regardless of the worktree's actual
        // branch.
        let main_dir = TempDir::new().unwrap();
        init_repo(main_dir.path());
        std::fs::write(main_dir.path().join("a.txt"), "1\n").unwrap();
        commit(main_dir.path(), "initial");

        let worktree_dir = TempDir::new().unwrap();
        let worktree_path = worktree_dir.path().join("wt");
        let output = Command::new("git")
            .args([
                "worktree",
                "add",
                "--orphan",
                "-b",
                "feature",
                worktree_path.to_str().unwrap(),
            ])
            .current_dir(main_dir.path())
            .output()
            .expect("git worktree add --orphan");
        assert!(
            output.status.success(),
            "git worktree add --orphan failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        // Sanity check: .git under the linked worktree is a file, not a dir.
        assert!(worktree_path.join(".git").is_file());

        // The worktree has no commits yet, so this exercises the
        // UnbornBranch fallback path — it must resolve the *worktree's*
        // gitdir (reporting "feature"), not fall back to "main".
        let branch = current_branch(&worktree_path).unwrap();
        assert_eq!(branch, "feature");
    }

    #[test]
    fn is_ancestor_true_for_stale_branch_behind_current() {
        let dir = TempDir::new().unwrap();
        init_repo(dir.path());
        std::fs::write(dir.path().join("a.txt"), "1\n").unwrap();
        commit(dir.path(), "initial");

        Command::new("git")
            .args(["branch", "stale"])
            .current_dir(dir.path())
            .output()
            .expect("git branch stale");

        std::fs::write(dir.path().join("b.txt"), "2\n").unwrap();
        commit(dir.path(), "advance main");

        let main_tip = branch_tip(dir.path(), "main").unwrap().unwrap();
        let stale_tip = branch_tip(dir.path(), "stale").unwrap().unwrap();

        assert!(is_ancestor(dir.path(), &stale_tip, &main_tip).unwrap());
        assert!(!is_ancestor(dir.path(), &main_tip, &stale_tip).unwrap());
    }

    #[test]
    fn is_stale_or_missing_branch_true_for_branch_merged_into_current() {
        let dir = TempDir::new().unwrap();
        init_repo(dir.path());
        std::fs::write(dir.path().join("a.txt"), "1\n").unwrap();
        commit(dir.path(), "initial");

        Command::new("git")
            .args(["checkout", "-b", "feature"])
            .current_dir(dir.path())
            .output()
            .expect("git checkout feature");
        std::fs::write(dir.path().join("b.txt"), "2\n").unwrap();
        commit(dir.path(), "feature work");

        Command::new("git")
            .args(["checkout", "main"])
            .current_dir(dir.path())
            .output()
            .expect("git checkout main");
        Command::new("git")
            .args(["merge", "--no-ff", "feature", "-m", "merge feature"])
            .current_dir(dir.path())
            .output()
            .expect("git merge feature");

        assert!(is_stale_or_missing_branch(dir.path(), "feature", "main").unwrap());
        assert!(!is_stale_or_missing_branch(dir.path(), "main", "main").unwrap());
        assert!(is_stale_or_missing_branch(dir.path(), "deleted", "main").unwrap());
    }

    #[test]
    fn is_ancestor_false_for_diverged_branches() {
        let dir = TempDir::new().unwrap();
        init_repo(dir.path());
        std::fs::write(dir.path().join("a.txt"), "1\n").unwrap();
        commit(dir.path(), "initial");

        Command::new("git")
            .args(["checkout", "-b", "feature"])
            .current_dir(dir.path())
            .output()
            .expect("git checkout feature");
        std::fs::write(dir.path().join("b.txt"), "2\n").unwrap();
        commit(dir.path(), "feature work");

        Command::new("git")
            .args(["checkout", "main"])
            .current_dir(dir.path())
            .output()
            .expect("git checkout main");
        std::fs::write(dir.path().join("c.txt"), "3\n").unwrap();
        commit(dir.path(), "main work");

        let main_tip = branch_tip(dir.path(), "main").unwrap().unwrap();
        let feature_tip = branch_tip(dir.path(), "feature").unwrap().unwrap();

        assert!(!is_ancestor(dir.path(), &feature_tip, &main_tip).unwrap());
        assert!(!is_ancestor(dir.path(), &main_tip, &feature_tip).unwrap());
    }

    #[test]
    fn find_commits_by_terms_empty_returns_empty() {
        let dir = TempDir::new().unwrap();
        init_repo(dir.path());
        commit(dir.path(), "initial");
        let results = find_commits_by_terms(dir.path(), &[], None, None).unwrap();
        assert!(results.is_empty());
    }

    #[test]
    fn find_commits_by_terms_matches_slug_case_insensitive() {
        let dir = TempDir::new().unwrap();
        init_repo(dir.path());
        std::fs::write(dir.path().join("work.txt"), "content\n").unwrap();
        commit(dir.path(), "task-42: add feature");
        commit(dir.path(), "unrelated change");

        let terms = vec!["TASK-42".to_string()];
        let results = find_commits_by_terms(dir.path(), &terms, None, None).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].matched_term, "TASK-42");
        assert!(results[0].subject.contains("task-42"));
    }

    #[test]
    fn find_commits_with_gaps_marks_message_and_file_matches() {
        let dir = TempDir::new().unwrap();
        init_repo(dir.path());
        std::fs::create_dir_all(dir.path().join("work")).unwrap();
        std::fs::write(dir.path().join("work/task-1.task.md"), "ticket\n").unwrap();
        commit(dir.path(), "scaffold");
        std::fs::write(dir.path().join("work/task-1.task.md"), "updated\n").unwrap();
        commit(dir.path(), "task-1: update ticket file");
        std::fs::write(dir.path().join("README.md"), "docs\n").unwrap();
        commit(dir.path(), "docs only");

        let terms = vec!["task-1".to_string()];
        let paths = vec!["work/task-1.task.md".to_string()];
        let results = find_commits_with_gaps(dir.path(), &terms, &paths, None).unwrap();
        assert_eq!(results.len(), 3);
        let matches: Vec<_> = results.iter().filter(|(_, m)| *m).collect();
        assert_eq!(
            matches.len(),
            2,
            "ticket commits should match, unrelated should not"
        );
        // Newest commit first — unrelated README change must not match.
        assert!(!results[0].1, "subject: {}", results[0].0.subject);
    }
}
