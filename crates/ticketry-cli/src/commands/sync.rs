use anyhow::Result;
use clap::Args;
use ticketry_core::{git, parser, Config};

#[derive(Args)]
pub struct IndexArgs {
    /// Re-index every branch from scratch, ignoring the incremental tip cache.
    #[arg(long)]
    pub full: bool,
}

pub fn run(args: IndexArgs) -> Result<()> {
    let (repo_root, config, db, _current_branch) = super::open_db()?;

    let worktrees = git::list_worktrees(&repo_root)?;
    let branches = git::list_local_branches(&repo_root)?;
    let mut total_indexed = 0;
    let mut total_errors = 0;
    let mut skipped_branches = 0;

    for branch in &branches {
        let has_worktree = worktrees.contains_key(branch.as_str());
        let tip = git::branch_tip(&repo_root, branch).ok().flatten();

        // Incremental fast path: a branch with no active worktree whose tip
        // hasn't moved since the last index cannot have changed, so skip it.
        // Worktree branches are always re-read because the filesystem may hold
        // uncommitted changes that the tip OID does not capture.
        if !args.full && !has_worktree {
            if let Some(ref tip_oid) = tip {
                if db.get_indexed_tip(branch)?.as_deref() == Some(tip_oid.as_str()) {
                    skipped_branches += 1;
                    continue;
                }
            }
        }

        db.clear_branch(branch)?;

        if let Some(worktree_path) = worktrees.get(branch.as_str()) {
            // Branch has an active worktree — read from the filesystem.
            let branch_config = Config::load(worktree_path).unwrap_or_else(|_| config.clone());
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
            let files = match git::read_ticket_files_from_branch(&repo_root, branch) {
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

        // Record the tip we just indexed so the next run can skip this branch
        // when nothing has moved.
        if let Some(tip_oid) = tip {
            db.set_indexed_tip(branch, &tip_oid)?;
        }
    }

    // Prune branches deleted since the last index so their stale tickets and
    // tip records don't linger in the database.
    let known: std::collections::HashSet<&str> = branches.iter().map(String::as_str).collect();
    let mut pruned = 0;
    for indexed in db.indexed_branches()? {
        if !known.contains(indexed.as_str()) {
            db.clear_branch(&indexed)?;
            db.clear_indexed_tip(&indexed)?;
            pruned += 1;
        }
    }

    let reindexed = branches.len() - skipped_branches;
    println!(
        "Indexed {reindexed} branch(es) ({} with active worktrees): {total_indexed} tickets{}{}{}",
        worktrees.len(),
        if skipped_branches > 0 {
            format!(", {skipped_branches} unchanged skipped")
        } else {
            String::new()
        },
        if pruned > 0 {
            format!(", {pruned} deleted branch(es) pruned")
        } else {
            String::new()
        },
        if total_errors > 0 {
            format!(" ({total_errors} files skipped)")
        } else {
            String::new()
        }
    );
    Ok(())
}
