use anyhow::{bail, Result};
use std::fs;
use ticketry_core::Config;

pub fn run() -> Result<()> {
    let cwd = std::env::current_dir()?;
    let repo_root = match ticketry_core::git::find_repo_root(&cwd) {
        Ok(r) => r,
        Err(_) => bail!("Not inside a git repository. Run `git init` first."),
    };

    let ticketry_dir = repo_root.join(".ticketry");

    // Create .ticketry/ (gitignored, never committed)
    fs::create_dir_all(&ticketry_dir)?;

    // Create .ticketry.toml only if it doesn't already exist
    let config_path = repo_root.join(".ticketry.toml");
    if config_path.exists() {
        println!(".ticketry.toml already exists — skipping scaffold");
    } else {
        let config_toml = r#"[statuses]
list = ["todo", "in-progress", "done", "blocked"]
default = "todo"

[ticket]
id_prefix = "task"
milestone_prefix = "milestone"
default_location = "work"
id_counter = 0
milestone_counter = 0
"#;
        fs::write(&config_path, config_toml)?;

        // Create the default work directory
        let work_dir = repo_root.join("work");
        fs::create_dir_all(&work_dir)?;
        fs::write(work_dir.join(".gitkeep"), "")?;

        println!("Created .ticketry.toml and work/ directory.");
    }

    // Ensure .ticketry/ (and its index.db) is gitignored.
    ensure_gitignore(&repo_root)?;
    // If .ticketry/ was accidentally committed before, untrack it now.
    let _ = std::process::Command::new("git")
        .args(["rm", "--cached", "-r", "-q", ".ticketry/"])
        .current_dir(&repo_root)
        .status();

    // Load config (guaranteed to exist at this point)
    let config = Config::load(&repo_root)?;

    // Write AGENTS.md
    let agents_path = repo_root.join("AGENTS.md");
    let agents_existed = agents_path.exists();
    fs::write(&agents_path, agents_md(&config))?;
    if agents_existed {
        println!("Updated AGENTS.md");
    } else {
        println!("Created AGENTS.md");
    }

    // Write CLAUDE.md: create with @include if absent, otherwise add include line
    let claude_path = repo_root.join("CLAUDE.md");
    if claude_path.exists() {
        let existing = fs::read_to_string(&claude_path)?;
        if !existing.contains("@AGENTS.md") {
            let mut content = existing;
            if !content.ends_with('\n') {
                content.push('\n');
            }
            content.push_str("\n@AGENTS.md\n");
            fs::write(&claude_path, content)?;
            println!("Added @AGENTS.md include to existing CLAUDE.md");
        } else {
            println!("CLAUDE.md already includes AGENTS.md — skipping");
        }
    } else {
        fs::write(&claude_path, "@AGENTS.md\n")?;
        println!("Created CLAUDE.md");
    }

    println!("ticketry initialized. Run `ticketry index` to build the database.");
    Ok(())
}

fn agents_md(config: &Config) -> String {
    let template = include_str!("../agents_template.md");
    template
        .replace("{{statuses}}", &config.statuses.list.join(", "))
        .replace("{{default_status}}", &config.statuses.default)
        .replace("{{id_prefix}}", &config.ticket.id_prefix)
        .replace("{{ms_prefix}}", &config.ticket.milestone_prefix)
        .replace("{{default_location}}", &config.ticket.default_location)
}

fn ensure_gitignore(repo_root: &std::path::Path) -> Result<()> {
    let gitignore = repo_root.join(".gitignore");
    // Use the directory pattern — covers index.db and everything else under .ticketry/.
    let entry = "/.ticketry/\n";

    if gitignore.exists() {
        let existing = fs::read_to_string(&gitignore)?;
        // Match the exact line rather than a substring to avoid false positives
        // (e.g. a comment mentioning ".ticketry").
        if existing.lines().any(|l| l.trim() == "/.ticketry/" || l.trim() == ".ticketry/") {
            println!(".ticketry/ already gitignored — skipping");
            return Ok(());
        }
        let mut content = existing;
        if !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(entry);
        fs::write(&gitignore, content)?;
        println!("Added .ticketry/ to .gitignore");
    } else {
        fs::write(&gitignore, entry)?;
        println!("Created .gitignore with .ticketry/");
    }
    Ok(())
}
