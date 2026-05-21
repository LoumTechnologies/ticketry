use anyhow::Result;
use ticketry_core::{git, parser, Config};

pub fn run() -> Result<()> {
    let (repo_root, config, db, _current_branch) = super::open_db()?;

    let worktrees = git::list_worktrees(&repo_root)?;
    let branches = git::list_local_branches(&repo_root)?;
    let mut total_indexed = 0;
    let mut total_errors = 0;

    for branch in &branches {
        db.clear_branch(branch)?;

        if let Some(worktree_path) = worktrees.get(branch.as_str()) {
            // Branch has an active worktree — read from the filesystem.
            let branch_config =
                Config::load(worktree_path).unwrap_or_else(|_| config.clone());
            let paths = match parser::scan_repo(worktree_path) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("Warning: cannot scan worktree for '{}': {}", branch, e);
                    continue;
                }
            };
            for path in paths {
                match parser::parse_ticket_file(&path, branch) {
                    Ok(ticket) => {
                        db.upsert_ticket(&ticket)?;
                        total_indexed += 1;
                    }
                    Err(e) => {
                        eprintln!("Warning [{}] {}: {}", branch, path.display(), e);
                        total_errors += 1;
                    }
                }
            }
            let _ = branch_config; // loaded for potential future use
        } else {
            // Branch is not checked out — read from git objects.
            let files =
                match git::read_ticket_files_from_branch(&repo_root, branch) {
                    Ok(f) => f,
                    Err(e) => {
                        eprintln!("Warning: cannot read branch '{}': {}", branch, e);
                        continue;
                    }
                };

            for (rel_path, content) in files {
                let fake_path = repo_root.join(&rel_path);
                match parser::parse_ticket_content(&content, &fake_path, branch) {
                    Ok(ticket) => {
                        db.upsert_ticket(&ticket)?;
                        total_indexed += 1;
                    }
                    Err(e) => {
                        eprintln!("Warning [{}] {}: {}", branch, rel_path, e);
                        total_errors += 1;
                    }
                }
            }
        }
    }

    println!(
        "Synced {} branches ({} with active worktrees): {total_indexed} tickets indexed{}",
        branches.len(),
        worktrees.len(),
        if total_errors > 0 {
            format!(" ({total_errors} skipped)")
        } else {
            String::new()
        }
    );
    Ok(())
}
