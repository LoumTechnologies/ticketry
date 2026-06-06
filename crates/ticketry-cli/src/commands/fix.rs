use anyhow::Result;

pub fn run() -> Result<()> {
    let (repo_root, _config, db, branch) = super::open_db()?;

    println!("Running health checks…");
    let issues = ticketry_core::health::run_checks(&db, &repo_root, &branch);

    let fixable: Vec<_> = issues.iter().filter(|i| i.fixable).collect();
    let unfixable: Vec<_> = issues.iter().filter(|i| !i.fixable).collect();

    if issues.is_empty() {
        println!("✓ No issues found.");
        return Ok(());
    }

    // Print unfixable issues.
    if !unfixable.is_empty() {
        println!("\n⚠ The following issues require manual resolution:\n");
        for issue in &unfixable {
            println!("  [{}] {}", issue.code, issue.title);
            for line in issue.detail.lines() {
                println!("    {line}");
            }
            println!();
        }
    }

    // Fix fixable issues.
    if !fixable.is_empty() {
        println!("Fixing {} issue(s)…\n", fixable.len());
        let fixed = ticketry_core::health::run_fixes(&db, &repo_root, &branch)?;
        for msg in &fixed {
            println!("  ✓ {msg}");
        }

        // Re-run checks to see if anything remains.
        let remaining = ticketry_core::health::run_checks(&db, &repo_root, &branch);
        if remaining.is_empty() {
            println!("\n✓ All fixable issues resolved.");
        } else {
            let leftover = remaining.iter().filter(|i| i.fixable).count();
            let manual = remaining.iter().filter(|i| !i.fixable).count();
            println!();
            if leftover > 0 {
                println!("  {leftover} fixable issue(s) could not be resolved.");
            }
            if manual > 0 {
                println!("  {manual} issue(s) require manual resolution (see above).");
            }
        }
    }

    Ok(())
}
