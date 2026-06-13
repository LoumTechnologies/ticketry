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
    // Redirect stderr to /dev/null to suppress "pathspec did not match"
    // when .ticketry/ was never tracked (the common case on first init).
    let _ = std::process::Command::new("git")
        .args(["rm", "--cached", "-r", "-q", ".ticketry/"])
        .current_dir(&repo_root)
        .stderr(std::process::Stdio::null())
        .status();

    // Load config (guaranteed to exist at this point)
    let config = Config::load(&repo_root)?;

    // Write AGENTS.md — append/update the ticketry section, never overwrite other content
    let agents_path = repo_root.join("AGENTS.md");
    let section = agents_md(&config);
    const SECTION_HEADING: &str = "## Ticketry — ticket management";
    const SECTION_END: &str = "[//]: # (END TICKETRY DESCRIPTION)";
    if agents_path.exists() {
        let existing = fs::read_to_string(&agents_path)?;
        if let Some(start) = existing.find(SECTION_HEADING) {
            // Replace the existing ticketry section up to the end sentinel (inclusive)
            let after_start = start + SECTION_HEADING.len();
            let end = existing[after_start..]
                .find(SECTION_END)
                .map(|i| after_start + i + SECTION_END.len())
                .unwrap_or(existing.len());
            let mut content = existing[..start].to_string();
            content.push_str(&section);
            content.push_str(&existing[end..]);
            fs::write(&agents_path, content)?;
        } else {
            let mut content = existing;
            if !content.ends_with('\n') {
                content.push('\n');
            }
            content.push('\n');
            content.push_str(&section);
            fs::write(&agents_path, content)?;
        }
        println!("Updated AGENTS.md");
    } else {
        fs::write(&agents_path, &section)?;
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

    // Install pre-commit hooks
    install_pre_commit_hook(&repo_root)?;

    println!("ticketry initialized. Run `ticketry index` to build the database.");

    // ── Thread Mode (multi-agent conversations) ──────────────────────
    println!();
    println!("── Thread Mode (multi-agent conversations)");
    println!();
    println!("  ticketry thread show <id>      view the conversation");
    println!("  ticketry thread history <id>   view pre-refactor thread");
    println!();
    println!("  Agents participate by editing the ticket body directly");
    println!("  and committing with standard git author env vars:");
    println!("    export GIT_AUTHOR_NAME=\"Opus (PM)\"");
    println!("    export GIT_AUTHOR_EMAIL=\"opus@example.com\"");
    println!("  Git blame IS the attribution layer — no signatures.");
    println!("  See AGENTS.md for details.");
    println!();

    Ok(())
}

/// The ticketry section of the pre-commit hook, delimited by sentinel comments
/// so existing hooks are preserved and our section can be updated idempotently.
const PRE_COMMIT_SECTION: &str = r#"### TICKETRY CHECKS ###
# Auto-generated by ticketry init. Do not edit between the sentinels.

# Block in-progress tickets without an assignee
for file in $(git diff --cached --name-only --diff-filter=ACM | grep -E '\.(task|milestone)\.md$'); do
    if [ -f "$file" ]; then
        status=$(grep '^status:' "$file" | head -1 | sed 's/^status: *//')
        assignee=$(grep '^assignee:' "$file" | head -1 | sed 's/^assignee: *//')
        if [ "$status" = "in-progress" ] && [ -z "$assignee" ]; then
            echo "ERROR: $file is in-progress but has no assignee"
            echo "       Set assignee: in the YAML frontmatter"
            exit 1
        fi
    fi
done

# Resolve depends_on slugs to canonical UUIDs
for file in $(git diff --cached --name-only --diff-filter=ACM | grep -E '\.(task|milestone)\.md$'); do
    if [ -f "$file" ]; then
        ticketry fix-depends "$file"
    fi
done
### END TICKETRY CHECKS ###
"#;

fn install_pre_commit_hook(repo_root: &std::path::Path) -> Result<()> {
    let hooks_dir = repo_root.join(".git").join("hooks");
    fs::create_dir_all(&hooks_dir)?;

    let hook_path = hooks_dir.join("pre-commit");

    if hook_path.exists() {
        let existing = fs::read_to_string(&hook_path)?;
        if existing.contains("### TICKETRY CHECKS ###") {
            // Replace the ticketry section
            let start = existing.find("### TICKETRY CHECKS ###").unwrap();
            let end = existing[start..]
                .find("### END TICKETRY CHECKS ###")
                .map(|i| start + i + "### END TICKETRY CHECKS ###".len())
                .unwrap_or(existing.len());
            let mut content = existing[..start].to_string();
            content.push_str(PRE_COMMIT_SECTION);
            content.push_str(&existing[end..]);
            fs::write(&hook_path, content)?;
        } else {
            // Append to existing hook
            let mut content = existing;
            if !content.ends_with('\n') {
                content.push('\n');
            }
            content.push('\n');
            content.push_str(PRE_COMMIT_SECTION);
            fs::write(&hook_path, content)?;
        }
    } else {
        fs::write(&hook_path, format!("#!/bin/sh\n{PRE_COMMIT_SECTION}"))?;
        // Make executable
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&hook_path)?.permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&hook_path, perms)?;
        }
    }

    println!("Installed pre-commit hook (assignee check)");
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
        if existing
            .lines()
            .any(|l| l.trim() == "/.ticketry/" || l.trim() == ".ticketry/")
        {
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
