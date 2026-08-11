//! Claude Code `SessionStart` hook that installs ticketry into cloud sessions.
//!
//! A cloud coding session (Claude Code on the web, a CI job, any fresh
//! container) clones the repo but not the binary, so `ticketry list` fails until
//! something installs it. `.instructions/ticketry.md` tells an agent *how*;
//! this hook removes the step entirely.
//!
//! Two files are written, matching the shape Claude Code expects:
//!
//! - `.claude/hooks/session-start.sh` — the installer, executable
//! - `.claude/settings.json` — registers that script under `hooks.SessionStart`
//!
//! Both must be committed to take effect for other people's sessions.

use anyhow::{Context, Result};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

use super::TICKETRY_REPO;

pub const HOOK_SCRIPT_REL: &str = ".claude/hooks/session-start.sh";
pub const SETTINGS_REL: &str = ".claude/settings.json";

/// The command registered in settings.json. `$CLAUDE_PROJECT_DIR` is expanded
/// by Claude Code to the repository root.
const HOOK_COMMAND: &str = "$CLAUDE_PROJECT_DIR/.claude/hooks/session-start.sh";

/// Marker used to recognise our own hook entry so re-running `init` updates it
/// instead of appending a duplicate.
const HOOK_MARKER: &str = ".claude/hooks/session-start.sh";

const SCRIPT_TEMPLATE: &str = r#"#!/usr/bin/env bash
# Installs ticketry so agent sessions can read and write this repo's tickets.
# Written by `ticketry init`. Safe to edit — re-running init leaves it alone.
set -euo pipefail

# Remote sessions only. On a developer's own machine, silently reinstalling a
# tool they already manage would be presumptuous.
if [ "${CLAUDE_CODE_REMOTE:-}" != "true" ]; then
  exit 0
fi

BIN_DIR="$HOME/.local/bin"
export PATH="$BIN_DIR:$PATH"

if ! command -v ticketry >/dev/null 2>&1; then
  echo "Installing ticketry..."
  # `|| true` matters: under `set -euo pipefail` a failed download would abort
  # the hook here with curl's exit code, breaking session startup instead of
  # degrading it. The capability check below decides what actually happened.
  curl -fsSL https://raw.githubusercontent.com/__REPO__/master/install.sh | bash || true
fi

# Persist PATH so later tool calls in this session still find the binary.
if [ -n "${CLAUDE_ENV_FILE:-}" ]; then
  echo "export PATH=\"$BIN_DIR:\$PATH\"" >> "$CLAUDE_ENV_FILE"
fi

# Never block a session on this. A missing ticketry degrades the session; a
# non-zero exit here would break it outright.
if ! command -v ticketry >/dev/null 2>&1; then
  echo "warning: could not install ticketry — tickets will not be queryable." >&2
  exit 0
fi

# Git hooks live in .git/hooks and are never committed, so a fresh clone has
# none; the SQLite index is gitignored and has to be built once before
# `ticketry list` returns anything. Both are what `init` is for in a new clone.
ticketry init >/dev/null 2>&1 || true
ticketry index >/dev/null 2>&1 || true

ticketry --version
"#;

#[derive(Debug)]
pub struct HookReport {
    pub script: PathBuf,
    pub settings: PathBuf,
    pub script_written: bool,
    pub settings_changed: bool,
}

/// Render the hook script for the configured upstream repo.
pub fn script_body() -> String {
    SCRIPT_TEMPLATE.replace("__REPO__", TICKETRY_REPO)
}

/// Install the hook script and register it in `.claude/settings.json`.
///
/// Idempotent: an existing script is left as-is (users are expected to tailor
/// it), and the settings entry is only appended when absent.
pub fn install(repo_root: &Path) -> Result<HookReport> {
    let script = repo_root.join(HOOK_SCRIPT_REL);
    let settings = repo_root.join(SETTINGS_REL);

    let script_written = if script.exists() {
        false
    } else {
        if let Some(parent) = script.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
        }
        fs::write(&script, script_body())
            .with_context(|| format!("could not write {}", script.display()))?;
        set_executable(&script)?;
        true
    };

    let settings_changed = register_hook(&settings)?;

    Ok(HookReport {
        script,
        settings,
        script_written,
        settings_changed,
    })
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> Result<()> {
    Ok(())
}

/// Merge our `SessionStart` entry into `settings.json`, preserving every other
/// key. Returns whether the file changed.
fn register_hook(settings_path: &Path) -> Result<bool> {
    let existing = if settings_path.exists() {
        let raw = fs::read_to_string(settings_path)
            .with_context(|| format!("could not read {}", settings_path.display()))?;
        if raw.trim().is_empty() {
            Value::Object(Map::new())
        } else {
            serde_json::from_str(&raw).with_context(|| {
                format!(
                    "{} is not valid JSON — fix or remove it, then re-run",
                    settings_path.display()
                )
            })?
        }
    } else {
        Value::Object(Map::new())
    };

    let mut root = match existing {
        Value::Object(map) => map,
        other => {
            anyhow::bail!(
                "{} contains {} at the top level, expected a JSON object",
                settings_path.display(),
                type_name(&other)
            )
        }
    };

    let updated = upsert_session_start(&mut root);
    if !updated {
        return Ok(false);
    }

    if let Some(parent) = settings_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = serde_json::to_string_pretty(&Value::Object(root))?;
    out.push('\n');
    fs::write(settings_path, out)
        .with_context(|| format!("could not write {}", settings_path.display()))?;
    Ok(true)
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

/// Add the hook entry if it is not already registered. Returns whether
/// anything changed.
fn upsert_session_start(root: &mut Map<String, Value>) -> bool {
    let hooks = root
        .entry("hooks")
        .or_insert_with(|| Value::Object(Map::new()));
    if !hooks.is_object() {
        // Someone put something unexpected here; replace rather than crash.
        *hooks = Value::Object(Map::new());
    }
    let hooks = hooks.as_object_mut().expect("hooks is an object");

    let session_start = hooks
        .entry("SessionStart")
        .or_insert_with(|| Value::Array(vec![]));
    if !session_start.is_array() {
        *session_start = Value::Array(vec![]);
    }
    let groups = session_start.as_array_mut().expect("SessionStart is array");

    if groups.iter().any(group_mentions_our_hook) {
        return false;
    }

    groups.push(json!({
        "hooks": [{ "type": "command", "command": HOOK_COMMAND }]
    }));
    true
}

fn group_mentions_our_hook(group: &Value) -> bool {
    group
        .get("hooks")
        .and_then(Value::as_array)
        .is_some_and(|entries| {
            entries.iter().any(|e| {
                e.get("command")
                    .and_then(Value::as_str)
                    .is_some_and(|c| c.contains(HOOK_MARKER))
            })
        })
}

/// Whether git ignores `path`. A hook inside an ignored directory never reaches
/// anyone else's session, which makes the whole feature a silent no-op.
pub fn is_git_ignored(repo_root: &Path, rel: &str) -> bool {
    std::process::Command::new("git")
        .args(["check-ignore", "-q", rel])
        .current_dir(repo_root)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ticketry-hook-{name}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn script_targets_the_configured_repo_and_guards_on_remote() {
        let body = script_body();
        assert!(body.contains(&format!(
            "https://raw.githubusercontent.com/{TICKETRY_REPO}/master/install.sh"
        )));
        // Must not reinstall over a developer's local toolchain.
        assert!(body.contains("CLAUDE_CODE_REMOTE"));
        // Must persist PATH, or later tool calls will not find the binary.
        assert!(body.contains("CLAUDE_ENV_FILE"));
    }

    #[test]
    fn failed_install_cannot_abort_session_startup() {
        let body = script_body();
        // Under `set -euo pipefail` an unguarded `curl | bash` propagates
        // curl's exit code and kills the hook, which breaks session startup
        // rather than merely degrading it.
        assert!(
            body.contains("| bash || true"),
            "the install must not be able to fail the hook"
        );
        // ...and the failure path has to end in a clean exit.
        assert!(body.contains("exit 0"));
    }

    #[test]
    fn install_writes_script_and_settings() {
        let repo = tmp("fresh");
        let report = install(&repo).unwrap();

        assert!(report.script_written);
        assert!(report.settings_changed);
        assert!(repo.join(HOOK_SCRIPT_REL).is_file());

        let settings: Value =
            serde_json::from_str(&fs::read_to_string(repo.join(SETTINGS_REL)).unwrap()).unwrap();
        let cmd = &settings["hooks"]["SessionStart"][0]["hooks"][0]["command"];
        assert_eq!(cmd, HOOK_COMMAND);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(repo.join(HOOK_SCRIPT_REL))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755, "hook script must be executable");
        }
    }

    #[test]
    fn install_is_idempotent() {
        let repo = tmp("idempotent");
        install(&repo).unwrap();
        let first = fs::read_to_string(repo.join(SETTINGS_REL)).unwrap();

        let second_report = install(&repo).unwrap();
        assert!(!second_report.script_written, "existing script kept as-is");
        assert!(!second_report.settings_changed, "no duplicate hook entry");
        assert_eq!(fs::read_to_string(repo.join(SETTINGS_REL)).unwrap(), first);

        let settings: Value = serde_json::from_str(&first).unwrap();
        assert_eq!(
            settings["hooks"]["SessionStart"].as_array().unwrap().len(),
            1
        );
    }

    #[test]
    fn install_preserves_unrelated_settings_and_other_hooks() {
        let repo = tmp("merge");
        fs::create_dir_all(repo.join(".claude")).unwrap();
        fs::write(
            repo.join(SETTINGS_REL),
            r#"{
  "permissions": { "allow": ["Bash(cargo test:*)"] },
  "hooks": {
    "PreToolUse": [{ "hooks": [{ "type": "command", "command": "echo pre" }] }],
    "SessionStart": [{ "hooks": [{ "type": "command", "command": "echo existing" }] }]
  }
}"#,
        )
        .unwrap();

        assert!(install(&repo).unwrap().settings_changed);

        let settings: Value =
            serde_json::from_str(&fs::read_to_string(repo.join(SETTINGS_REL)).unwrap()).unwrap();
        // Unrelated keys survive.
        assert_eq!(settings["permissions"]["allow"][0], "Bash(cargo test:*)");
        assert_eq!(
            settings["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
            "echo pre"
        );
        // The pre-existing SessionStart entry is kept, ours is appended.
        let groups = settings["hooks"]["SessionStart"].as_array().unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0]["hooks"][0]["command"], "echo existing");
        assert_eq!(groups[1]["hooks"][0]["command"], HOOK_COMMAND);
    }

    #[test]
    fn install_does_not_clobber_a_customised_script() {
        let repo = tmp("custom");
        fs::create_dir_all(repo.join(".claude/hooks")).unwrap();
        fs::write(repo.join(HOOK_SCRIPT_REL), "#!/bin/sh\n# hand tuned\n").unwrap();

        let report = install(&repo).unwrap();
        assert!(!report.script_written);
        assert_eq!(
            fs::read_to_string(repo.join(HOOK_SCRIPT_REL)).unwrap(),
            "#!/bin/sh\n# hand tuned\n"
        );
    }

    #[test]
    fn invalid_settings_json_is_reported_not_overwritten() {
        let repo = tmp("badjson");
        fs::create_dir_all(repo.join(".claude")).unwrap();
        fs::write(repo.join(SETTINGS_REL), "{ not json").unwrap();

        let err = install(&repo).unwrap_err();
        assert!(
            format!("{err:#}").contains("not valid JSON"),
            "unexpected error: {err:#}"
        );
        // The user's file is left exactly as they had it.
        assert_eq!(
            fs::read_to_string(repo.join(SETTINGS_REL)).unwrap(),
            "{ not json"
        );
    }

    #[test]
    fn empty_settings_file_is_treated_as_empty_object() {
        let repo = tmp("empty");
        fs::create_dir_all(repo.join(".claude")).unwrap();
        fs::write(repo.join(SETTINGS_REL), "\n").unwrap();

        assert!(install(&repo).unwrap().settings_changed);
        let settings: Value =
            serde_json::from_str(&fs::read_to_string(repo.join(SETTINGS_REL)).unwrap()).unwrap();
        assert_eq!(
            settings["hooks"]["SessionStart"][0]["hooks"][0]["command"],
            HOOK_COMMAND
        );
    }
}
