use git2::{BranchType, Repository};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

pub fn find_repo_root(start: &Path) -> Result<PathBuf> {
    let repo = Repository::discover(start)?;
    repo.workdir()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| Error::Git(git2::Error::from_str("Repository has no working directory")))
}

pub fn current_branch(repo_root: &Path) -> Result<String> {
    let repo = Repository::open(repo_root)?;
    let result = repo.head();
    match result {
        Ok(head) => Ok(head.shorthand().unwrap_or("HEAD").to_string()),
        Err(e) if e.code() == git2::ErrorCode::UnbornBranch => {
            // New repo with no commits: read the symbolic HEAD target
            let content = std::fs::read_to_string(repo_root.join(".git").join("HEAD"))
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
                Ok(std::str::from_utf8(blob.content())
                    .ok()
                    .map(str::to_string))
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
    let text = std::str::from_utf8(&output.stdout).unwrap_or("").trim().to_string();
    if text.is_empty() {
        return Ok(None);
    }
    let (hash, author) = text.split_once(' ').unwrap_or((&text, "?"));
    Ok(Some((hash.to_string(), author.to_string())))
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
        let name = match entry.name() {
            Some(n) => n,
            None => return git2::TreeWalkResult::Ok,
        };

        // Skip .git and .ticketry directories
        if name == ".git" || name == ".ticketry" {
            return git2::TreeWalkResult::Skip;
        }

        if !name.ends_with(".task.md") && !name.ends_with(".milestone.md") {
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
