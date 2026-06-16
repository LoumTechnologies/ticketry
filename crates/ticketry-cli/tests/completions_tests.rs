/// Integration tests for `ticketry completions`.
use std::process::Command;

fn ticketry(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ticketry"))
        .args(args)
        .output()
        .expect("ticketry command")
}

#[test]
fn completions_bash_includes_subcommands() {
    let out = ticketry(&["completions", "bash"]);
    let stdout = String::from_utf8_lossy(&out.stdout);

    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("ticketry"));
    for sub in ["list", "show", "new", "board", "completions"] {
        assert!(
            stdout.contains(sub),
            "bash completion missing subcommand: {sub}"
        );
    }
}

#[test]
fn completions_zsh_includes_subcommands() {
    let out = ticketry(&["completions", "zsh"]);
    let stdout = String::from_utf8_lossy(&out.stdout);

    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("#compdef ticketry"));
    for sub in ["list", "show", "new", "board", "completions"] {
        assert!(
            stdout.contains(sub),
            "zsh completion missing subcommand: {sub}"
        );
    }
}

#[test]
fn completions_fish_includes_subcommands() {
    let out = ticketry(&["completions", "fish"]);
    let stdout = String::from_utf8_lossy(&out.stdout);

    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("complete -c ticketry"));
    for sub in ["list", "show", "new", "board", "completions"] {
        assert!(
            stdout.contains(sub),
            "fish completion missing subcommand: {sub}"
        );
    }
}

#[test]
fn completions_rejects_unknown_shell() {
    let out = ticketry(&["completions", "nushell"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(!out.status.success());
    assert!(stderr.contains("invalid value") || stderr.contains("possible values"));
}
