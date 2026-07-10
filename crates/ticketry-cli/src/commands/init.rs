use anyhow::{bail, Result};
use std::fs;
use ticketry_core::{config::DEFAULT_AUTOMATIONS_TOML, templates, Config};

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
        let config_toml = format!(
            r#"[statuses]
list = ["draft", "todo", "in-progress", "done", "blocked", "archived"]
default = "todo"
terminal = ["done", "archived"]

[ticket]
id_prefix = "task"
milestone_prefix = "milestone"
doc_prefix = "doc"
decision_prefix = "decision"
default_location = "work"
{DEFAULT_AUTOMATIONS_TOML}"#
        );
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

    // Write default body templates for configured (or built-in) ticket types.
    let template_types: Vec<String> = if config.ticket_types.is_empty() {
        templates::BUILTIN_TEMPLATE_TYPES
            .iter()
            .map(|t| (*t).to_string())
            .collect()
    } else {
        config.ticket_types.iter().map(|t| t.name.clone()).collect()
    };
    let created = templates::scaffold_body_templates(&repo_root, &template_types, |type_name| {
        default_body_template(type_name)
    })?;
    if created.is_empty() {
        println!("Body templates already present — skipping scaffold");
    } else {
        println!(
            "Created {} body template(s) in .ticketry/templates/",
            created.len()
        );
    }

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

    // Install the non-blocking background auto-index hooks and turn the feature
    // on by default. The enable-marker lives under .ticketry/ (gitignored), so
    // this on/off state is never committed.
    install_auto_index_hooks(&repo_root)?;
    crate::commands::autoindex::enable(&ticketry_dir)?;
    println!("Enabled background auto-indexing (toggle with `ticketry autoindex on|off`)");

    println!("ticketry initialized. Run `ticketry index` to build the database.");
    println!();
    println!("`ticketry init` is idempotent and (re)installs the local git hooks");
    println!("that keep the index fresh. Git hooks live in .git/hooks and are never");
    println!("committed, so run `ticketry init` once in every new clone to set them up.");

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

# Staged ticket paths are read NUL-delimited (git diff -z) and the resulting
# list is split only on newlines (IFS restricted below), not spaces, so a
# ticket path containing a space is treated as a single file rather than
# being word-split into bogus paths that silently skip the checks below.
# (`read -d ''` is a bash-ism unsupported by dash, the /bin/sh on many
# systems, so NUL bytes are converted to newlines instead.)
__ticketry_ifs=$IFS
IFS='
'

# Block in-progress tickets without an assignee
for file in $(git diff -z --cached --name-only --diff-filter=ACM | tr '\0' '\n' | grep -E '\.(task|milestone|doc)\.md$'); do
    if [ -f "$file" ]; then
        status=$(grep '^status:' "$file" | head -1 | sed 's/^status: *//')
        assignee=$(grep '^assignee:' "$file" | head -1 | sed 's/^assignee: *//')
        if [ "$status" = "in-progress" ] && [ -z "$assignee" ]; then
            echo "ERROR: $file is in-progress but has no assignee"
            echo "       Set assignee: in the YAML frontmatter"
            IFS=$__ticketry_ifs
            exit 1
        fi
    fi
done

# Resolve depends_on slugs to canonical UUIDs
for file in $(git diff -z --cached --name-only --diff-filter=ACM | tr '\0' '\n' | grep -E '\.(task|milestone|doc)\.md$'); do
    if [ -f "$file" ]; then
        ticketry fix-depends "$file"
    fi
done

IFS=$__ticketry_ifs

# Normalize ticket references in staged markdown files and enforce workflow rules
ticketry fix --staged || exit 1

# Warn when committed agent sections are stale (does not block the commit)
ticketry agents --check
### END TICKETRY CHECKS ###
"#;

fn hooks_dir(repo_root: &std::path::Path) -> std::path::PathBuf {
    // Respect core.hooksPath if configured, otherwise default to .git/hooks
    let output = std::process::Command::new("git")
        .args(["config", "core.hooksPath"])
        .current_dir(repo_root)
        .output()
        .ok()
        .and_then(|o| {
            if o.status.success() {
                let path = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if !path.is_empty() {
                    return Some(repo_root.join(&path));
                }
            }
            None
        });
    output.unwrap_or_else(|| repo_root.join(".git").join("hooks"))
}

fn install_pre_commit_hook(repo_root: &std::path::Path) -> Result<()> {
    let hooks = hooks_dir(repo_root);
    upsert_hook_section(
        &hooks,
        "pre-commit",
        PRE_COMMIT_SECTION,
        "### TICKETRY CHECKS ###",
        "### END TICKETRY CHECKS ###",
    )?;
    println!(
        "Installed pre-commit hook (assignee check, depends-on, reference normalization, workflow rules, agents check) to {}",
        hooks.display()
    );
    Ok(())
}

/// Git hooks that fire after the repository state changes. Each gets a
/// non-blocking background `ticketry index` so the SQLite index stays fresh
/// without slowing the git operation down.
///
/// - `post-commit`  — after a commit lands
/// - `post-merge`   — after `git pull` / `git merge`
/// - `post-checkout`— after switching branches (and after `git clone`)
/// - `post-rewrite` — after `git rebase` / `git commit --amend`
pub const AUTO_INDEX_HOOKS: &[&str] =
    &["post-commit", "post-merge", "post-checkout", "post-rewrite"];

const AUTO_INDEX_START: &str = "### TICKETRY AUTO-INDEX ###";
const AUTO_INDEX_END: &str = "### END TICKETRY AUTO-INDEX ###";

/// The auto-index hook body. Detaches a background `ticketry index` so git
/// never waits on it. Gated on the `.ticketry/autoindex-enabled` marker
/// (gitignored, so the on/off state is per-clone and never committed) and on
/// `ticketry` being on PATH.
const AUTO_INDEX_SECTION: &str = r#"### TICKETRY AUTO-INDEX ###
# Auto-generated by ticketry init. Do not edit between the sentinels.
# Non-blocking background reindex after git state changes.
# Toggle with `ticketry autoindex on|off` (state lives in .ticketry/, uncommitted).
__ticketry_root=$(git rev-parse --show-toplevel 2>/dev/null)
if [ -n "$__ticketry_root" ] && [ -f "$__ticketry_root/.ticketry/autoindex-enabled" ] && command -v ticketry >/dev/null 2>&1; then
    ( cd "$__ticketry_root" && ticketry index >/dev/null 2>&1 </dev/null & )
fi
### END TICKETRY AUTO-INDEX ###
"#;

fn install_auto_index_hooks(repo_root: &std::path::Path) -> Result<()> {
    let hooks = hooks_dir(repo_root);
    for hook in AUTO_INDEX_HOOKS {
        upsert_hook_section(
            &hooks,
            hook,
            AUTO_INDEX_SECTION,
            AUTO_INDEX_START,
            AUTO_INDEX_END,
        )?;
    }
    println!(
        "Installed background auto-index hooks ({}) to {}",
        AUTO_INDEX_HOOKS.join(", "),
        hooks.display()
    );
    Ok(())
}

/// Idempotently write `section` (delimited by `start`/`end` sentinels) into the
/// named git hook. An existing ticketry section is replaced in place; an
/// unrelated existing hook is preserved and the section appended; a missing
/// hook is created with a shebang and made executable.
fn upsert_hook_section(
    hooks_dir: &std::path::Path,
    hook_name: &str,
    section: &str,
    start: &str,
    end: &str,
) -> Result<()> {
    fs::create_dir_all(hooks_dir)?;
    let hook_path = hooks_dir.join(hook_name);

    if hook_path.exists() {
        let existing = fs::read_to_string(&hook_path)?;
        if let Some(start_idx) = existing.find(start) {
            // Replace the existing ticketry section in place.
            let end_idx = existing[start_idx..]
                .find(end)
                .map(|i| start_idx + i + end.len())
                .unwrap_or(existing.len());
            let mut content = existing[..start_idx].to_string();
            content.push_str(section);
            content.push_str(&existing[end_idx..]);
            fs::write(&hook_path, content)?;
        } else {
            // Append our section, leaving the unrelated hook body intact.
            let mut content = existing;
            if !content.ends_with('\n') {
                content.push('\n');
            }
            content.push('\n');
            content.push_str(section);
            fs::write(&hook_path, content)?;
        }
    } else {
        fs::write(&hook_path, format!("#!/bin/sh\n{section}"))?;
        make_executable(&hook_path)?;
    }
    Ok(())
}

#[cfg(unix)]
fn make_executable(path: &std::path::Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = fs::metadata(path)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms)?;
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_path: &std::path::Path) -> Result<()> {
    Ok(())
}

fn default_body_template(type_name: &str) -> Option<&'static str> {
    match type_name {
        "task" => Some(include_str!("../body_templates/task.md")),
        "epic" => Some(include_str!("../body_templates/epic.md")),
        "bug" => Some(include_str!("../body_templates/bug.md")),
        _ => Some(include_str!("../body_templates/task.md")),
    }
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
    let entry = "/.ticketry/index.db";

    if gitignore.exists() {
        let existing = fs::read_to_string(&gitignore)?;
        if existing.lines().any(|l| l.trim() == entry) {
            println!(".ticketry/index.db already gitignored — skipping");
            return Ok(());
        }

        // Replace a broad /.ticketry/ entry so templates under .ticketry/ stay committable.
        let lines: Vec<&str> = existing.lines().collect();
        let has_broad_entry = lines.iter().any(|l| {
            let trimmed = l.trim();
            trimmed == "/.ticketry/" || trimmed == ".ticketry/"
        });

        let mut content = if has_broad_entry {
            let filtered: Vec<&str> = lines
                .into_iter()
                .filter(|l| {
                    let trimmed = l.trim();
                    trimmed != "/.ticketry/" && trimmed != ".ticketry/"
                })
                .collect();
            let mut out = filtered.join("\n");
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out
        } else {
            let mut out = existing;
            if !out.ends_with('\n') {
                out.push('\n');
            }
            out
        };

        content.push_str(entry);
        content.push('\n');
        fs::write(&gitignore, content)?;
        if has_broad_entry {
            println!("Replaced broad .ticketry/ gitignore entry with .ticketry/index.db");
        } else {
            println!("Added .ticketry/index.db to .gitignore");
        }
    } else {
        fs::write(&gitignore, format!("{entry}\n"))?;
        println!("Created .gitignore with .ticketry/index.db");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::PRE_COMMIT_SECTION;

    /// The generated pre-commit hook must read staged paths NUL-delimited
    /// (`git diff -z`) and split the result only on newlines, never on the
    /// shell's default IFS (which includes spaces) — otherwise a ticket path
    /// containing a space is silently word-split into bogus paths and its
    /// checks are skipped. See task-187.
    #[test]
    fn pre_commit_section_reads_staged_files_nul_delimited() {
        // Uses `git diff -z` so filenames survive without shell/quoting surprises.
        assert!(
            PRE_COMMIT_SECTION.contains("git diff -z --cached --name-only --diff-filter=ACM"),
            "hook must read staged paths with `git diff -z`"
        );

        // Restricts IFS to newline before the `for file in $(...)` loops so a
        // space inside a single path is not treated as a field separator.
        assert!(
            PRE_COMMIT_SECTION.contains("IFS='\n'"),
            "hook must restrict IFS to newline before splitting the file list"
        );

        // The old, buggy pattern — reading name-only output straight into a
        // `for` loop under the shell's default (space-splitting) IFS — must
        // no longer appear.
        assert!(
            !PRE_COMMIT_SECTION
                .contains("for file in $(git diff --cached --name-only --diff-filter=ACM"),
            "hook must not word-split `git diff --name-only` output under default IFS"
        );
    }
}
