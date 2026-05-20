use anyhow::Result;
use ticketry_core::{git, parser, Config};

pub fn run() -> Result<()> {
    let (repo_root, config, db, _current_branch) = super::open_db()?;

    // Build a map of branch -> worktree working directory for all active worktrees.
    // For these branches we read from the filesystem so uncommitted changes are captured.
    let worktrees = git::list_worktrees(&repo_root)?;

    let branches = git::list_local_branches(&repo_root)?;
    let work_subpath = "work/";
    let mut total_indexed = 0;
    let mut total_errors = 0;

    for branch in &branches {
        db.clear_branch(branch)?;

        if let Some(worktree_path) = worktrees.get(branch.as_str()) {
            let work_dir = worktree_path.join("work");
            let branch_config = Config::load(&work_dir).unwrap_or_else(|_| config.clone());
            let paths = match parser::scan_work_dir(&work_dir, &branch_config) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("Warning: cannot scan worktree for '{}': {}", branch, e);
                    continue;
                }
            };
            for path in paths {
                match parser::parse_ticket_file(&path, &work_dir, branch, &branch_config) {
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
        } else {
            let files =
                match git::read_ticket_files_from_branch(&repo_root, branch, work_subpath) {
                    Ok(f) => f,
                    Err(e) => {
                        eprintln!("Warning: cannot read branch '{}': {}", branch, e);
                        continue;
                    }
                };

            let fake_work = repo_root.join("work");
            let branch_config = load_branch_config(&repo_root, branch).unwrap_or(config.clone());

            for (rel_path, content) in files {
                let fake_path = repo_root.join(&rel_path);
                match parser::parse_ticket_content(
                    &content,
                    &fake_path,
                    &fake_work,
                    branch,
                    &branch_config,
                ) {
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

fn load_branch_config(repo_root: &std::path::Path, branch: &str) -> Option<Config> {
    let content = git::read_file_from_branch(repo_root, branch, "work/config.toml")
        .ok()
        .flatten()?;
    toml::from_str::<Config>(&content).ok()
}
