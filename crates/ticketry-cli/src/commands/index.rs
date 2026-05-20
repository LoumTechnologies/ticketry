use anyhow::Result;
use ticketry_core::parser;

pub fn run() -> Result<()> {
    let (repo_root, config, db, branch) = super::open_db()?;
    let work_dir = repo_root.join("work");

    db.clear_branch(&branch)?;

    let paths = parser::scan_work_dir(&work_dir, &config)?;
    let total = paths.len();
    let mut indexed = 0;
    let mut errors = 0;

    for path in paths {
        match parser::parse_ticket_file(&path, &work_dir, &branch, &config) {
            Ok(ticket) => {
                db.upsert_ticket(&ticket)?;
                indexed += 1;
            }
            Err(e) => {
                eprintln!("Warning: skipping {}: {}", path.display(), e);
                errors += 1;
            }
        }
    }

    println!(
        "Indexed {indexed}/{total} tickets on branch '{branch}'{}",
        if errors > 0 {
            format!(" ({errors} skipped)")
        } else {
            String::new()
        }
    );
    Ok(())
}
