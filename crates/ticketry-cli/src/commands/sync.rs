use anyhow::Result;
use ticketry_core::{git, parser, Config};

pub fn run() -> Result<()> {
    let (repo_root, config, db, current_branch) = super::open_db()?;

    let branches = git::list_local_branches(&repo_root)?;
    let work_subpath = "work/";

    let mut total_indexed = 0;
    let mut total_errors = 0;

    for branch in &branches {
        db.clear_branch(branch)?;

        if *branch == current_branch {
            // For the current branch, read directly from the filesystem
            let work_dir = repo_root.join("work");
            let paths = parser::scan_work_dir(&work_dir, &config)?;
            for path in paths {
                match parser::parse_ticket_file(&path, &work_dir, branch, &config) {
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
            // For other branches, read from git objects
            let files =
                match git::read_ticket_files_from_branch(&repo_root, branch, work_subpath) {
                    Ok(f) => f,
                    Err(e) => {
                        eprintln!("Warning: cannot read branch '{}': {}", branch, e);
                        continue;
                    }
                };

            for (rel_path, content) in files {
                let fake_path = repo_root.join(&rel_path);
                let fake_work = repo_root.join("work");

                // Load config from the branch if it exists, fall back to current
                let branch_config = load_branch_config(&repo_root, branch).unwrap_or(config.clone());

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
        "Synced {} branches: {total_indexed} tickets indexed{}",
        branches.len(),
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
