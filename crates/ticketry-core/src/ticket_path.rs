use std::path::Path;

use crate::error::{Error, Result};

/// Repo-relative path for display. Returns `"?"` if the path is not under
/// `repo_root` or is not valid UTF-8.
pub fn relative(repo_root: &Path, ticket_path: &Path) -> String {
    ticket_path
        .strip_prefix(repo_root)
        .ok()
        .and_then(|p| p.to_str())
        .unwrap_or("?")
        .to_string()
}

/// Absolute path for display.
pub fn absolute(ticket_path: &Path) -> String {
    ticket_path.to_string_lossy().into_owned()
}

/// Repo-relative UTF-8 path for git and filesystem operations.
pub fn relative_utf8<'a>(repo_root: &Path, ticket_path: &'a Path) -> Result<&'a str> {
    let rel_path = ticket_path
        .strip_prefix(repo_root)
        .map_err(|_| Error::Git(git2::Error::from_str("ticket path is not within repo root")))?;
    rel_path
        .to_str()
        .ok_or_else(|| Error::Git(git2::Error::from_str("non-UTF-8 ticket path")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn relative_strips_repo_root() {
        let root = Path::new("/repo");
        let ticket = Path::new("/repo/work/task-1.task.md");
        assert_eq!(relative(root, ticket), "work/task-1.task.md");
    }

    #[test]
    fn relative_returns_question_mark_when_outside_repo() {
        let root = Path::new("/repo");
        let ticket = Path::new("/other/task-1.task.md");
        assert_eq!(relative(root, ticket), "?");
    }

    #[test]
    fn absolute_returns_lossy_string() {
        let ticket = PathBuf::from("/repo/work/task-1.task.md");
        assert_eq!(absolute(&ticket), "/repo/work/task-1.task.md");
    }

    #[test]
    fn relative_utf8_succeeds_for_in_repo_path() {
        let root = Path::new("/repo");
        let ticket = Path::new("/repo/work/task-1.task.md");
        assert_eq!(relative_utf8(root, ticket).unwrap(), "work/task-1.task.md");
    }

    #[test]
    fn relative_utf8_errors_when_outside_repo() {
        let root = Path::new("/repo");
        let ticket = Path::new("/other/task-1.task.md");
        assert!(relative_utf8(root, ticket).is_err());
    }
}
