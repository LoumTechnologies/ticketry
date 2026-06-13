use anyhow::Result;
use clap::Args;

#[derive(Args)]
pub struct FixRefsArgs {
    /// Markdown files to normalize (paths relative to repo root).
    /// If not provided, normalizes all .md files in the repo.
    pub files: Vec<String>,
}

pub fn run(args: FixRefsArgs) -> Result<()> {
    let (repo_root, _config, db, branch) = super::open_db_quiet()?;

    let index = ticketry_core::reference::TicketIndex::from_db(&db, &repo_root, &branch)?;

    if index.slug_to_path.is_empty() && index.id_to_path.is_empty() {
        println!("No tickets indexed — nothing to normalize.");
        return Ok(());
    }

    if args.files.is_empty() {
        // Normalize all markdown files
        let (files, bare, stale) =
            ticketry_core::reference::normalize_all_files(&repo_root, &index)?;

        if files == 0 {
            println!("All references are already normalized.");
        } else {
            println!(
                "Fixed {bare} bare reference(s) and {stale} stale link(s) in {files} file(s)."
            );
        }
    } else {
        // Normalize specific files
        let mut total_bare = 0usize;
        let mut total_stale = 0usize;
        let mut modified = 0usize;

        for file in &args.files {
            let abs_path = repo_root.join(file);
            let content = match std::fs::read_to_string(&abs_path) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("  {file}: error reading: {e}");
                    continue;
                }
            };
            let rel_path = std::path::Path::new(file);
            let result = ticketry_core::reference::normalize_file(&content, &index, rel_path);

            if result.is_modified() {
                std::fs::write(&abs_path, &result.content)?;
                modified += 1;
                total_bare += result.bare_refs_fixed;
                total_stale += result.stale_links_fixed;

                let mut parts: Vec<String> = Vec::new();
                if result.bare_refs_fixed > 0 {
                    parts.push(format!("{} bare ref(s) → links", result.bare_refs_fixed));
                }
                if result.stale_links_fixed > 0 {
                    parts.push(format!(
                        "{} stale link(s) updated",
                        result.stale_links_fixed
                    ));
                }
                println!("  {file}: {}", parts.join(", "));

                // Re-stage the modified file
                let _ = std::process::Command::new("git")
                    .args(["add", file])
                    .current_dir(&repo_root)
                    .status();
            } else {
                println!("  {file}: already normalized");
            }
        }

        if modified > 0 {
            println!(
                "\nFixed {total_bare} bare reference(s) and {total_stale} stale link(s) in {modified} file(s)."
            );
        }
    }

    Ok(())
}
