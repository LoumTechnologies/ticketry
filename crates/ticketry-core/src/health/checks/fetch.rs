use std::path::Path;

use super::super::HealthIssue;
use crate::git::git_dir;

/// Duration after which the last fetch/pull is considered stale.
const STALE_FETCH_HOURS: u64 = 6;

/// Check whether `git fetch` (or `git pull`) hasn't been run recently.
/// A stale FETCH_HEAD means the local view of remote branches may be out of
/// date, which can cause false STATUS_CONFLICT warnings and missed updates.
pub(crate) fn check_stale_fetch(issues: &mut Vec<HealthIssue>, repo_root: &Path) {
    // Resolve the real gitdir rather than assuming repo_root/.git — in a
    // linked worktree .git is a file, not the directory holding FETCH_HEAD.
    let Ok(git_dir) = git_dir(repo_root) else {
        return;
    };
    let fetch_head = git_dir.join("FETCH_HEAD");
    let mtime = match std::fs::metadata(&fetch_head) {
        Ok(meta) => match meta.modified() {
            Ok(t) => t,
            Err(_) => return,
        },
        Err(_) => return, // no FETCH_HEAD yet (fresh clone, never fetched)
    };

    let elapsed = match std::time::SystemTime::now().duration_since(mtime) {
        Ok(d) => d,
        Err(_) => return, // clock skew
    };

    let hours = elapsed.as_secs() / 3600;
    if hours < STALE_FETCH_HOURS {
        return;
    }

    let detail = if hours >= 24 {
        format!(
            "The last git fetch was {} days ago. Run `git fetch --all` to update \
             your local view of remote branches. Stale branch data can cause \
             false STATUS_CONFLICT warnings and hide recent ticket changes.",
            hours / 24
        )
    } else {
        format!(
            "The last git fetch was {} hours ago (threshold: {}h). Run `git fetch --all` \
             to update your local view of remote branches.",
            hours, STALE_FETCH_HOURS
        )
    };

    issues.push(HealthIssue::warn(
        "STALE_FETCH",
        format!("Last git fetch was {} hours ago", hours),
        detail,
        false, // not auto-fixable — requires network
    ));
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
        std::fs::write(dir.join("a.txt"), "1\n").unwrap();
        Command::new("git")
            .args(["add", "-A"])
            .current_dir(dir)
            .output()
            .expect("git add");
        Command::new("git")
            .args(["commit", "-m", "initial"])
            .current_dir(dir)
            .output()
            .expect("git commit");
    }

    /// Set a file's mtime to `hours_ago` hours in the past.
    fn set_old_mtime(path: &Path, hours_ago: u64) {
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(hours_ago * 3600);
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_times(std::fs::FileTimes::new().set_modified(old))
            .expect("set mtime");
    }

    #[test]
    fn stale_fetch_detected_in_linked_worktree() {
        // Reproduces task-185: FETCH_HEAD is a per-worktree file living under
        // `<main>/.git/worktrees/<name>/FETCH_HEAD`, not under
        // `<worktree>/.git/FETCH_HEAD` (which doesn't exist, since `.git` in
        // a linked worktree is a file, not a directory). The check must
        // resolve the real gitdir to find it.
        let main_dir = TempDir::new().unwrap();
        init_repo(main_dir.path());

        let worktree_parent = TempDir::new().unwrap();
        let worktree_path = worktree_parent.path().join("wt");
        let output = Command::new("git")
            .args([
                "worktree",
                "add",
                "-b",
                "feature",
                worktree_path.to_str().unwrap(),
            ])
            .current_dir(main_dir.path())
            .output()
            .expect("git worktree add");
        assert!(
            output.status.success(),
            "git worktree add failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(worktree_path.join(".git").is_file());

        let real_git_dir = git_dir(&worktree_path).unwrap();
        let fetch_head = real_git_dir.join("FETCH_HEAD");
        std::fs::write(&fetch_head, "old fetch\n").unwrap();
        set_old_mtime(&fetch_head, STALE_FETCH_HOURS + 1);

        let mut issues = Vec::new();
        check_stale_fetch(&mut issues, &worktree_path);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "STALE_FETCH");
    }

    #[test]
    fn no_warning_when_fetch_head_absent() {
        let dir = TempDir::new().unwrap();
        init_repo(dir.path());

        let mut issues = Vec::new();
        check_stale_fetch(&mut issues, dir.path());
        assert!(issues.is_empty());
    }
}
