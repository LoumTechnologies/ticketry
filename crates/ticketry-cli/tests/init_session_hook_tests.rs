//! CLI-level coverage for `ticketry init`'s SessionStart hook offer.
//!
//! The unit tests in `commands::session_hook` cover file/JSON mechanics. These
//! pin the behaviour that only shows up through the real binary: that a
//! non-interactive `init` never blocks on a prompt nobody can answer, and that
//! the flags do what they say.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn temp_repo(name: &str) -> PathBuf {
    let repo = std::env::temp_dir().join(format!("ticketry-init-hook-{name}"));
    let _ = fs::remove_dir_all(&repo);
    fs::create_dir_all(&repo).unwrap();
    for args in [
        vec!["init", "-b", "master"],
        vec!["config", "user.name", "Test"],
        vec!["config", "user.email", "t@test.com"],
    ] {
        let out = Command::new("git")
            .args(&args)
            .current_dir(&repo)
            .output()
            .expect("git");
        assert!(out.status.success(), "git {args:?} failed");
    }
    repo
}

fn ticketry(repo: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ticketry"))
        .args(args)
        .current_dir(repo)
        // stdin is a pipe, not a TTY — the non-interactive case.
        .stdin(std::process::Stdio::null())
        .output()
        .expect("ticketry")
}

#[test]
fn init_without_a_tty_does_not_prompt_and_installs_nothing() {
    let repo = temp_repo("nontty");
    let out = ticketry(&repo, &["init"]);
    assert!(out.status.success());

    let stdout = String::from_utf8_lossy(&out.stdout);
    // It must advertise the option without asking a question nobody can answer.
    assert!(
        stdout.contains("--session-hook"),
        "expected an opt-in tip, got:\n{stdout}"
    );
    assert!(
        !repo.join(".claude").exists(),
        "must not install a hook that was never agreed to"
    );
}

#[test]
fn init_session_hook_flag_installs_without_prompting() {
    let repo = temp_repo("flag");
    let out = ticketry(&repo, &["init", "--session-hook"]);
    assert!(out.status.success());

    let script = repo.join(".claude/hooks/session-start.sh");
    let settings = repo.join(".claude/settings.json");
    assert!(script.is_file(), "hook script not written");
    assert!(settings.is_file(), "settings not written");

    let body = fs::read_to_string(&script).unwrap();
    assert!(body.contains("install.sh"), "hook must install ticketry");

    let json: serde_json::Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap())
        .expect("settings.json must be valid JSON");
    assert_eq!(
        json["hooks"]["SessionStart"][0]["hooks"][0]["command"],
        "$CLAUDE_PROJECT_DIR/.claude/hooks/session-start.sh"
    );
}

#[test]
fn init_no_session_hook_flag_skips_silently() {
    let repo = temp_repo("noflag");
    let out = ticketry(&repo, &["init", "--no-session-hook"]);
    assert!(out.status.success());

    assert!(!repo.join(".claude").exists());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("--session-hook"),
        "an explicit opt-out should not be nagged at:\n{stdout}"
    );
}

#[test]
fn rerunning_init_keeps_the_hook_without_asking_again() {
    let repo = temp_repo("rerun");
    ticketry(&repo, &["init", "--session-hook"]);

    // Customise the script the way a user might.
    let script = repo.join(".claude/hooks/session-start.sh");
    fs::write(&script, "#!/bin/sh\n# hand tuned\n").unwrap();

    // A plain re-run (no flag, no TTY) must not discard their edits, and must
    // not silently drop the hook either.
    let out = ticketry(&repo, &["init"]);
    assert!(out.status.success());
    assert_eq!(
        fs::read_to_string(&script).unwrap(),
        "#!/bin/sh\n# hand tuned\n",
        "re-running init must not clobber a customised hook"
    );
    assert!(repo.join(".claude/settings.json").is_file());
}

#[test]
fn session_hook_flags_are_mutually_exclusive() {
    let repo = temp_repo("conflict");
    let out = ticketry(&repo, &["init", "--session-hook", "--no-session-hook"]);
    assert!(!out.status.success(), "conflicting flags must be rejected");
}

#[test]
fn generated_hook_is_a_no_op_outside_remote_sessions() {
    // Running it on a developer's own machine must not reinstall anything.
    let repo = temp_repo("localnoop");
    ticketry(&repo, &["init", "--session-hook"]);

    let out = Command::new("bash")
        .arg(repo.join(".claude/hooks/session-start.sh"))
        .current_dir(&repo)
        .env_remove("CLAUDE_CODE_REMOTE")
        .output()
        .expect("run hook");

    assert!(out.status.success(), "hook must exit cleanly");
    assert!(
        String::from_utf8_lossy(&out.stdout).trim().is_empty(),
        "hook should stay silent on a local machine"
    );
    assert!(
        !repo.join(".ticketry/index.db").exists(),
        "hook must not do work outside remote sessions"
    );
}
