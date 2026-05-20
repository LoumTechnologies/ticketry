use git2::{BranchType, Repository};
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

/// Read all `.md` files under `work_subpath` from a specific branch.
/// Returns `(relative_path_from_repo_root, content)` pairs.
pub fn read_ticket_files_from_branch(
    repo_root: &Path,
    branch_name: &str,
    work_subpath: &str,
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
        let full_path = format!("{full_root}{name}");

        if !full_path.starts_with(work_subpath) {
            return git2::TreeWalkResult::Ok;
        }
        if !name.ends_with(".md") {
            return git2::TreeWalkResult::Ok;
        }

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
