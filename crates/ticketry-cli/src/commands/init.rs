use anyhow::{bail, Result};
use clap::Args;
use std::fs;
use std::io::{IsTerminal, Write};
use ticketry_core::{config::DEFAULT_AUTOMATIONS_TOML, templates, Config};

use super::session_hook;

#[derive(Args)]
pub struct InitArgs {
    /// Install the Claude Code SessionStart hook that installs ticketry in
    /// cloud coding sessions, without prompting.
    #[arg(long, conflicts_with = "no_session_hook")]
    pub session_hook: bool,

    /// Skip the SessionStart hook without prompting.
    #[arg(long = "no-session-hook", conflicts_with = "session_hook")]
    pub no_session_hook: bool,
}

pub fn run(args: InitArgs) -> Result<()> {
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

    // Ensure local-only index artifacts are gitignored.
    ensure_gitignore(&repo_root)?;
    // Untrack local-only index files if they were ever committed. Do not
    // `git rm --cached -r .ticketry/` — body templates under
    // `.ticketry/templates/` are intentionally committed.
    for local_only in [
        ".ticketry/index.db",
        ".ticketry/index.db-journal",
        ".ticketry/autoindex-enabled",
    ] {
        let _ = std::process::Command::new("git")
            .args(["rm", "--cached", "-q", local_only])
            .current_dir(&repo_root)
            .stderr(std::process::Stdio::null())
            .status();
    }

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

    // Agent instructions: standalone module under .instructions/ + @ include in AGENTS.md.
    // (Do not embed marked bodies into AGENTS.md / CLAUDE.md.)
    use ticketry_core::agents::{
        install_module, migrate_legacy_root_sections, render_agents_section, render_product_module,
        CONFIG_MODULE_ID, PRODUCT_MODULE_ID,
    };

    // Migrate older installs that embedded product/config prose between markers.
    for root_file in ["AGENTS.md", "WORKFLOW.md"] {
        if migrate_legacy_root_sections(&repo_root, root_file)? {
            println!("Migrated legacy ticketry section out of {root_file}");
        }
    }

    let product_body = render_product_module(&config);
    let product = install_module(&repo_root, PRODUCT_MODULE_ID, &product_body)?;
    println!(
        "Installed agent product manual → {}",
        product
            .path
            .strip_prefix(&repo_root)
            .unwrap_or(&product.path)
            .display()
    );

    let config_body = render_agents_section(&config, Some(&repo_root));
    let config_mod = install_module(&repo_root, CONFIG_MODULE_ID, &config_body)?;
    println!(
        "Installed agent config summary → {}",
        config_mod
            .path
            .strip_prefix(&repo_root)
            .unwrap_or(&config_mod.path)
            .display()
    );
    println!("Ensured @.instructions includes in AGENTS.md and @AGENTS.md in CLAUDE.md");

    // Install pre-commit hooks
    install_pre_commit_hook(&repo_root)?;

    // Install the non-blocking background auto-index hooks and turn the feature
    // on by default. The enable-marker lives under .ticketry/ (gitignored), so
    // this on/off state is never committed.
    install_auto_index_hooks(&repo_root)?;
    crate::commands::autoindex::enable(&ticketry_dir)?;
    println!("Enabled background auto-indexing (toggle with `ticketry autoindex on|off`)");

    maybe_install_session_hook(&repo_root, &args)?;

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
    println!("  See .instructions/ticketry.md (included from AGENTS.md) for details.");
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

/// Offer (or, with a flag, just do) the Claude Code `SessionStart` hook.
///
/// The prompt only appears on a TTY. `init` is run by scripts, CI, and agents,
/// and blocking those on stdin nobody will type into would be worse than not
/// offering at all — so non-interactive runs print how to opt in and move on.
fn maybe_install_session_hook(repo_root: &std::path::Path, args: &InitArgs) -> Result<()> {
    if args.no_session_hook {
        return Ok(());
    }

    let already_installed = repo_root.join(session_hook::HOOK_SCRIPT_REL).exists();

    let wanted = if args.session_hook {
        true
    } else if already_installed {
        // Keep the registration in settings.json in step, but do not re-ask.
        true
    } else if std::io::stdin().is_terminal() {
        prompt_yes_no(
            "\nSet up a Claude Code SessionStart hook so cloud sessions install\n\
             ticketry automatically? [y/N] ",
        )?
    } else {
        println!();
        println!("Tip: `ticketry init --session-hook` adds a Claude Code SessionStart hook");
        println!("that installs ticketry automatically in cloud coding sessions.");
        false
    };

    if !wanted {
        return Ok(());
    }

    let report = session_hook::install(repo_root)?;
    let rel = |p: &std::path::Path| p.strip_prefix(repo_root).unwrap_or(p).display().to_string();

    if report.script_written {
        println!("Installed SessionStart hook → {}", rel(&report.script));
    } else {
        println!(
            "SessionStart hook already present → {}",
            rel(&report.script)
        );
    }
    if report.settings_changed {
        println!("Registered the hook in {}", rel(&report.settings));
    }

    // A hook inside an ignored directory never reaches anyone else's session,
    // which would make this whole feature a silent no-op.
    if session_hook::is_git_ignored(repo_root, session_hook::SETTINGS_REL) {
        println!();
        println!(
            "warning: {} is gitignored, so the hook will not",
            session_hook::SETTINGS_REL
        );
        println!("reach cloud sessions. Git cannot re-include a file inside an ignored");
        println!("directory, so replace a broad `.claude/` rule in .gitignore with the");
        println!("specific local-only paths instead, e.g. `.claude/settings.local.json`.");
    } else {
        println!("Commit both files so other people's sessions pick the hook up.");
    }

    Ok(())
}

fn prompt_yes_no(question: &str) -> Result<bool> {
    print!("{question}");
    std::io::stdout().flush()?;
    let mut answer = String::new();
    if std::io::stdin().read_line(&mut answer)? == 0 {
        return Ok(false); // EOF — treat as declined.
    }
    Ok(matches!(
        answer.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

fn ensure_gitignore(repo_root: &std::path::Path) -> Result<()> {
    let gitignore = repo_root.join(".gitignore");
    // Local-only artifacts. Templates under .ticketry/templates/ stay committed.
    const ENTRIES: &[&str] = &[
        "/.ticketry/index.db",
        "/.ticketry/index.db-journal",
        "/.ticketry/autoindex-enabled",
    ];

    if gitignore.exists() {
        let existing = fs::read_to_string(&gitignore)?;
        let lines: Vec<&str> = existing.lines().collect();
        let has_broad_entry = lines.iter().any(|l| {
            let trimmed = l.trim();
            trimmed == "/.ticketry/" || trimmed == ".ticketry/"
        });

        let missing: Vec<&str> = ENTRIES
            .iter()
            .copied()
            .filter(|e| !existing.lines().any(|l| l.trim() == *e))
            .collect();

        if missing.is_empty() && !has_broad_entry {
            println!(".ticketry local state already gitignored — skipping");
            return Ok(());
        }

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

        for entry in ENTRIES {
            if !content.lines().any(|l| l.trim() == *entry) {
                content.push_str(entry);
                content.push('\n');
            }
        }
        fs::write(&gitignore, content)?;
        if has_broad_entry {
            println!("Replaced broad .ticketry/ gitignore entry with local-only paths");
        } else {
            println!("Updated .gitignore with .ticketry local-only paths");
        }
    } else {
        let mut content = String::new();
        for entry in ENTRIES {
            content.push_str(entry);
            content.push('\n');
        }
        fs::write(&gitignore, content)?;
        println!("Created .gitignore with .ticketry local-only paths");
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
