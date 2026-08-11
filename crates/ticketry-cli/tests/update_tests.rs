//! End-to-end coverage for `ticketry update`.
//!
//! These exercise the real download → verify → extract → self-replace path by
//! pointing `TICKETRY_UPDATE_BASE_URL` at a `file://` directory, so no network
//! and no live release are needed. The binary under test is copied into a temp
//! directory first, so `current_exe()` resolves there and the update replaces
//! that copy rather than the build artifact in `target/`.
//!
//! Unix-only: the fixtures are built with `tar`, and the published Windows
//! assets are bare `.exe` files that take a different (extraction-free) path.
#![cfg(unix)]

use sha2::{Digest, Sha256};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TAG: &str = "v9.9.9";

/// Mirrors `update::target_for` for the platform the tests run on.
fn target() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        (os, arch) => panic!("unpublished test platform: {os}/{arch}"),
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ticketry-update-it-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Build a release directory holding tarballs for `bins` plus a SHA256SUMS
/// generated the same way `.github/workflows/release.yml` generates it.
fn make_release(root: &Path, bins: &[(&str, &str)]) -> PathBuf {
    let release = root.join("release");
    let staging = root.join("staging");
    fs::create_dir_all(&release).unwrap();
    fs::create_dir_all(&staging).unwrap();

    let mut sums = String::new();
    for (bin, contents) in bins {
        fs::write(staging.join(bin), contents).unwrap();
        let asset = format!("{bin}-{TAG}-{}.tar.gz", target());
        let status = Command::new("tar")
            .arg("-czf")
            .arg(release.join(&asset))
            .arg("-C")
            .arg(&staging)
            .arg(bin)
            .status()
            .unwrap();
        assert!(status.success(), "failed to build fixture {asset}");

        let bytes = fs::read(release.join(&asset)).unwrap();
        let mut h = Sha256::new();
        h.update(&bytes);
        sums.push_str(&format!("{:x}  {asset}\n", h.finalize()));
    }
    fs::write(release.join("SHA256SUMS"), sums).unwrap();
    release
}

/// Copy the real CLI into `dir` so the update replaces that copy.
fn install_cli(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let dest = dir.join("ticketry");
    fs::copy(env!("CARGO_BIN_EXE_ticketry"), &dest).unwrap();
    fs::set_permissions(&dest, fs::Permissions::from_mode(0o755)).unwrap();
    dest
}

fn run_update(cli: &Path, release: &Path, extra: &[&str]) -> Output {
    Command::new(cli)
        .arg("update")
        .args(["--tag", TAG])
        .args(extra)
        .env(
            "TICKETRY_UPDATE_BASE_URL",
            format!("file://{}", release.display()),
        )
        .output()
        .expect("run ticketry update")
}

#[test]
fn update_replaces_the_running_binary() {
    let root = scratch("replace");
    let release = make_release(&root, &[("ticketry", "NEW CLI PAYLOAD")]);
    let install = root.join("bin");
    let cli = install_cli(&install);

    let out = run_update(&cli, &release, &[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "update failed:\nstdout={stdout}\nstderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    // The binary that was running has been swapped for the release payload.
    assert_eq!(fs::read_to_string(&cli).unwrap(), "NEW CLI PAYLOAD");
    assert!(stdout.contains("Updated to v9.9.9"));
    // Executable bit survives the swap, or the next invocation would fail.
    assert_eq!(
        fs::metadata(&cli).unwrap().permissions().mode() & 0o777,
        0o755
    );
    // No staging turds left in the install dir.
    assert!(!install.join(".ticketry.new").exists());
}

#[test]
fn update_also_replaces_ticketry_mcp_when_installed_alongside() {
    let root = scratch("mcp");
    let release = make_release(
        &root,
        &[("ticketry", "NEW CLI"), ("ticketry-mcp", "NEW MCP")],
    );
    let install = root.join("bin");
    let cli = install_cli(&install);
    let mcp = install.join("ticketry-mcp");
    fs::write(&mcp, "OLD MCP").unwrap();

    let out = run_update(&cli, &release, &[]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    assert_eq!(fs::read_to_string(&cli).unwrap(), "NEW CLI");
    assert_eq!(fs::read_to_string(&mcp).unwrap(), "NEW MCP");
}

#[test]
fn update_skips_ticketry_mcp_when_not_installed() {
    let root = scratch("no-mcp");
    let release = make_release(
        &root,
        &[("ticketry", "NEW CLI"), ("ticketry-mcp", "NEW MCP")],
    );
    let install = root.join("bin");
    let cli = install_cli(&install);

    let out = run_update(&cli, &release, &[]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    assert_eq!(fs::read_to_string(&cli).unwrap(), "NEW CLI");
    // A CLI-only install must not gain an MCP binary it never had.
    assert!(!install.join("ticketry-mcp").exists());
    assert!(String::from_utf8_lossy(&out.stdout).contains("not installed alongside"));
}

#[test]
fn update_refuses_a_tampered_download_and_changes_nothing() {
    let root = scratch("tampered");
    let release = make_release(&root, &[("ticketry", "NEW CLI PAYLOAD")]);
    let install = root.join("bin");
    let cli = install_cli(&install);
    let before = fs::read(&cli).unwrap();

    // Corrupt the asset, leaving SHA256SUMS advertising the original digest.
    let asset = release.join(format!("ticketry-{TAG}-{}.tar.gz", target()));
    let mut bytes = fs::read(&asset).unwrap();
    bytes.extend_from_slice(b"evil");
    fs::write(&asset, bytes).unwrap();

    let out = run_update(&cli, &release, &[]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(!out.status.success(), "tampered download must not succeed");
    assert!(stderr.contains("checksum mismatch"), "stderr={stderr}");
    // Critically: the installed binary is untouched.
    assert_eq!(fs::read(&cli).unwrap(), before);
}

#[test]
fn update_fails_when_the_asset_is_missing() {
    let root = scratch("missing");
    // A release that publishes only the MCP server, not the CLI.
    let release = make_release(&root, &[("ticketry-mcp", "NEW MCP")]);
    let install = root.join("bin");
    let cli = install_cli(&install);
    let before = fs::read(&cli).unwrap();

    let out = run_update(&cli, &release, &[]);
    assert!(!out.status.success());
    assert_eq!(fs::read(&cli).unwrap(), before);
}

#[test]
fn dry_run_verifies_but_writes_nothing() {
    let root = scratch("dry-run");
    let release = make_release(&root, &[("ticketry", "NEW CLI PAYLOAD")]);
    let install = root.join("bin");
    let cli = install_cli(&install);
    let before = fs::read(&cli).unwrap();

    let out = run_update(&cli, &release, &["--dry-run"]);
    let stdout = String::from_utf8_lossy(&out.stdout);

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("Dry run"), "stdout={stdout}");
    assert_eq!(fs::read(&cli).unwrap(), before);
}

#[test]
fn check_reports_without_installing() {
    let root = scratch("check");
    let release = make_release(&root, &[("ticketry", "NEW CLI PAYLOAD")]);
    let install = root.join("bin");
    let cli = install_cli(&install);
    let before = fs::read(&cli).unwrap();

    let out = run_update(&cli, &release, &["--check"]);
    let stdout = String::from_utf8_lossy(&out.stdout);

    assert!(out.status.success());
    // v9.9.9 is newer than the compiled-in version, so an update is offered.
    assert!(stdout.contains("An update is available"), "stdout={stdout}");
    assert_eq!(fs::read(&cli).unwrap(), before);
}

#[test]
fn update_is_idempotent_when_already_current() {
    let root = scratch("current");
    let release = make_release(&root, &[("ticketry", "NEW CLI PAYLOAD")]);
    let install = root.join("bin");
    let cli = install_cli(&install);

    // Ask for the version this binary already is.
    let current = format!("v{}", env!("CARGO_PKG_VERSION"));
    let out = Command::new(&cli)
        .arg("update")
        .args(["--tag", &current])
        .env(
            "TICKETRY_UPDATE_BASE_URL",
            format!("file://{}", release.display()),
        )
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("Already up to date"), "stdout={stdout}");
}
