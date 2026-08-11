//! `ticketry update` — replace the running binaries with a published release.
//!
//! Ticketry is offline by default: nothing here runs unless the user explicitly
//! types `ticketry update`. There is deliberately no background version check,
//! because that would break the "never touches the network" guarantee the rest
//! of the tool is built on.
//!
//! Downloads shell out to `curl` rather than linking an HTTP client. Every TLS
//! stack available to us (rustls via ring/aws-lc-rs, or native-tls via openssl)
//! adds native code to the build, and openssl in the dependency graph is
//! precisely what kept the cross-compiled and Windows release builds broken.
//! `curl` ships on macOS, effectively every Linux, and Windows 10 1803+, so
//! this keeps the release matrix free of a network stack it never otherwise
//! needs. Archive extraction uses the system `tar` for the same reason; on
//! Windows the published asset is a bare `.exe` and needs no extraction.

use anyhow::{bail, Context, Result};
use clap::Args;
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const REPO: &str = "LoumTechnologies/ticketry";
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Binaries shipped in a release, updated together so the CLI and the MCP
/// server never drift apart.
const BINARIES: [&str; 2] = ["ticketry", "ticketry-mcp"];

#[derive(Args)]
pub struct UpdateArgs {
    /// Report whether a newer release exists without installing anything
    #[arg(long)]
    pub check: bool,

    /// Install a specific release tag (e.g. `v0.2.0`) instead of the latest.
    /// Allows downgrading.
    ///
    /// Named `--tag` rather than `--version` so it cannot be confused with the
    /// top-level `ticketry --version`; `--version` stays as a hidden alias.
    #[arg(long = "tag", alias = "version", value_name = "TAG")]
    pub tag: Option<String>,

    /// Reinstall even when the current version is already up to date
    #[arg(long)]
    pub force: bool,

    /// Download and verify, but do not replace any binary
    #[arg(long)]
    pub dry_run: bool,
}

pub fn run(args: UpdateArgs) -> Result<()> {
    let target = detect_target().with_context(|| {
        format!(
            "no published build for {}/{}. Build from source with:\n    \
             cargo install --git https://github.com/{REPO} ticketry-cli ticketry-mcp",
            std::env::consts::OS,
            std::env::consts::ARCH,
        )
    })?;

    let tag = match &args.tag {
        Some(v) => normalize_tag(v),
        None => resolve_latest_tag()?,
    };
    let latest = tag.trim_start_matches('v');

    println!("current: v{CURRENT_VERSION}");
    println!("latest:  {tag}");

    let ordering = compare_versions(CURRENT_VERSION, latest);

    if args.check {
        match ordering {
            Ordering::Less => {
                println!("\nAn update is available. Run `ticketry update` to install it.")
            }
            Ordering::Equal => println!("\nAlready up to date."),
            Ordering::Greater => {
                println!("\nRunning a newer build than the latest release.");
            }
        }
        return Ok(());
    }

    if ordering == Ordering::Equal && !args.force {
        println!("\nAlready up to date. Use --force to reinstall.");
        return Ok(());
    }
    if ordering == Ordering::Greater && args.tag.is_none() && !args.force {
        println!(
            "\nRunning a newer build (v{CURRENT_VERSION}) than the latest release ({tag}).\n\
             Use --force to install it anyway, or --tag <TAG> to pick a release."
        );
        return Ok(());
    }

    let install_dir = install_dir()?;
    let tmp = TempDir::new()?;
    let sums = fetch_checksums(&tag, tmp.path());

    // Stage and verify every binary before replacing any of them, so a failure
    // partway through cannot leave a half-updated install behind.
    let mut staged = Vec::new();
    for name in BINARIES {
        match stage_binary(name, &tag, target, tmp.path(), sums.as_deref()) {
            Ok(path) => staged.push((name, path)),
            Err(e) if name == "ticketry" => return Err(e),
            // ticketry-mcp is optional: a user may have installed only the CLI.
            Err(e) => println!("  skipping {name}: {e}"),
        }
    }

    if args.dry_run {
        println!(
            "\nDry run: verified {} binaries, nothing written.",
            staged.len()
        );
        return Ok(());
    }

    for (name, src) in &staged {
        let dest = install_dir.join(exe_name(name));
        // Only replace binaries that are actually installed here. The CLI is
        // always present (we are running it); the MCP server may not be.
        if *name != "ticketry" && !dest.exists() {
            println!("  {name} is not installed alongside ticketry — skipping");
            continue;
        }
        replace_binary(src, &dest)
            .with_context(|| format!("failed to replace {}", dest.display()))?;
        println!("  → {}", dest.display());
    }

    println!("\nUpdated to {tag}.");
    Ok(())
}

// ── Platform ─────────────────────────────────────────────────────────────────

/// Map the running platform onto a release target triple. Kept in lockstep with
/// the build matrix in `.github/workflows/release.yml`.
fn detect_target() -> Option<&'static str> {
    target_for(std::env::consts::OS, std::env::consts::ARCH)
}

fn target_for(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some("x86_64-unknown-linux-gnu"),
        ("linux", "aarch64") => Some("aarch64-unknown-linux-gnu"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        // Only an x64 Windows build is published; Windows on ARM runs it
        // under emulation, and reports "x86_64" to a process running emulated.
        ("windows", "x86_64") => Some("x86_64-pc-windows-msvc"),
        _ => None,
    }
}

fn exe_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// The directory holding the running executable — where the update lands.
fn install_dir() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("could not locate the running ticketry binary")?;
    // Resolve symlinks so a symlinked binary updates the real file, not the link.
    let exe = fs::canonicalize(&exe).unwrap_or(exe);
    let dir = exe
        .parent()
        .context("running binary has no parent directory")?
        .to_path_buf();

    // Fail early with an actionable message rather than after downloading.
    if !is_writable(&dir) {
        bail!(
            "{} is not writable.\n  Re-run with elevated permissions, or reinstall with:\n    \
             curl -fsSL https://raw.githubusercontent.com/{REPO}/master/install.sh | bash",
            dir.display()
        );
    }
    Ok(dir)
}

fn is_writable(dir: &Path) -> bool {
    let probe = dir.join(".ticketry-write-probe");
    match fs::write(&probe, b"") {
        Ok(()) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

// ── Version resolution ───────────────────────────────────────────────────────

fn normalize_tag(v: &str) -> String {
    if v.starts_with('v') {
        v.to_string()
    } else {
        format!("v{v}")
    }
}

/// Resolve the latest tag by following the `releases/latest` redirect. Unlike
/// `api.github.com`, this is not capped at 60 requests/hour per IP.
fn resolve_latest_tag() -> Result<String> {
    let url = format!("https://github.com/{REPO}/releases/latest");
    let out = Command::new("curl")
        .args([
            "-fsSLI",
            "-o",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        ])
        .args(["-w", "%{url_effective}", &url])
        .output()
        .context(
            "could not run `curl`, which ticketry uses to download releases.\n  \
             Install curl, or reinstall with the install script.",
        )?;

    if !out.status.success() {
        bail!(
            "could not reach GitHub to resolve the latest release.\n  {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }

    let effective = String::from_utf8_lossy(&out.stdout);
    tag_from_release_url(effective.trim())
        .map(str::to_string)
        .with_context(|| {
            format!(
                "could not determine the latest release of {REPO}. \
             The repository may have no published releases yet — see \
             https://github.com/{REPO}/releases"
            )
        })
}

/// Pull the tag out of a `.../releases/tag/v1.2.3` URL.
fn tag_from_release_url(url: &str) -> Option<&str> {
    let tag = url.rsplit_once("/tag/")?.1;
    let tag = tag.split(['?', '#']).next()?;
    (!tag.is_empty()).then_some(tag)
}

/// Compare dotted numeric versions. Any pre-release suffix (`-rc1`) is ignored
/// for ordering; it only matters that the numeric triples differ.
fn compare_versions(a: &str, b: &str) -> Ordering {
    let parts = |v: &str| -> Vec<u64> {
        v.split('.')
            .map(|p| {
                let digits: String = p.chars().take_while(char::is_ascii_digit).collect();
                digits.parse().unwrap_or(0)
            })
            .collect()
    };
    let (a, b) = (parts(a), parts(b));
    let len = a.len().max(b.len());
    for i in 0..len {
        let ord = a.get(i).unwrap_or(&0).cmp(b.get(i).unwrap_or(&0));
        if ord != Ordering::Equal {
            return ord;
        }
    }
    Ordering::Equal
}

// ── Download and verify ──────────────────────────────────────────────────────

fn asset_name(bin: &str, tag: &str, target: &str) -> String {
    if target.contains("windows") {
        format!("{bin}-{tag}-{target}.exe")
    } else {
        format!("{bin}-{tag}-{target}.tar.gz")
    }
}

/// Base URL that release assets hang off.
///
/// `TICKETRY_UPDATE_BASE_URL` exists so the integration tests can point the
/// whole download/verify/replace path at a `file://` directory instead of
/// GitHub. It is not a supported knob: anyone able to set it in your
/// environment can already run arbitrary code as you, so it widens nothing.
fn release_base(tag: &str) -> String {
    match std::env::var("TICKETRY_UPDATE_BASE_URL") {
        Ok(base) if !base.is_empty() => base.trim_end_matches('/').to_string(),
        _ => format!("https://github.com/{REPO}/releases/download/{tag}"),
    }
}

fn download(url: &str, dest: &Path) -> Result<()> {
    let out = Command::new("curl")
        .args(["-fsSL", url, "-o"])
        .arg(dest)
        .output()
        .context("could not run `curl`, which ticketry uses to download releases")?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

/// Fetch `SHA256SUMS` for a release. Older releases may not publish one, in
/// which case we warn and continue rather than blocking the update.
fn fetch_checksums(tag: &str, tmp: &Path) -> Option<String> {
    let url = format!("{}/SHA256SUMS", release_base(tag));
    let dest = tmp.join("SHA256SUMS");
    if download(&url, &dest).is_err() {
        println!("warning: no SHA256SUMS published for {tag} — skipping checksum verification");
        return None;
    }
    fs::read_to_string(&dest).ok()
}

/// Look up a filename in `sha256sum` output (`<hex>  <name>`, optionally `*name`
/// for binary mode).
fn sha_for<'a>(sums: &'a str, filename: &str) -> Option<&'a str> {
    sums.lines().find_map(|line| {
        let (hash, name) = line.split_once(char::is_whitespace)?;
        let name = name.trim_start().trim_start_matches('*');
        (name == filename).then_some(hash)
    })
}

fn sha256_file(path: &Path) -> Result<String> {
    let bytes = fs::read(path)?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok(format!("{:x}", hasher.finalize()))
}

/// Download one binary, verify it, and unpack it into `tmp`. Returns the path
/// to the staged executable — nothing is installed yet.
fn stage_binary(
    bin: &str,
    tag: &str,
    target: &str,
    tmp: &Path,
    sums: Option<&str>,
) -> Result<PathBuf> {
    let asset = asset_name(bin, tag, target);
    let url = format!("{}/{asset}", release_base(tag));
    let archive = tmp.join(&asset);

    println!("Downloading {bin} {tag} for {target}...");
    download(&url, &archive).with_context(|| {
        format!("no asset {asset} in release {tag} — see https://github.com/{REPO}/releases/{tag}")
    })?;

    if let Some(sums) = sums {
        let expected = sha_for(sums, &asset)
            .with_context(|| format!("{asset} is not listed in SHA256SUMS"))?;
        let actual = sha256_file(&archive)?;
        if !actual.eq_ignore_ascii_case(expected) {
            bail!("checksum mismatch for {asset}\n  expected: {expected}\n  actual:   {actual}");
        }
    }

    if target.contains("windows") {
        // Windows assets are bare executables.
        return Ok(archive);
    }

    let status = Command::new("tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(tmp)
        .status()
        .context("could not run `tar`, which ticketry uses to unpack releases")?;
    if !status.success() {
        bail!("failed to extract {asset}");
    }

    let extracted = tmp.join(bin);
    if !extracted.exists() {
        bail!("{asset} did not contain a {bin} binary");
    }
    Ok(extracted)
}

// ── Installation ─────────────────────────────────────────────────────────────

/// Replace `dest` with `src`.
///
/// On Unix a rename over a running binary is safe: the running process keeps
/// the old inode. On Windows the running image is locked, so the old file is
/// moved aside first and cleaned up on a later run.
fn replace_binary(src: &Path, dest: &Path) -> Result<()> {
    // Stage in the destination directory so the final step is a same-filesystem
    // rename, which is atomic — a crash cannot leave a truncated binary.
    let dir = dest
        .parent()
        .context("destination has no parent directory")?;
    let staged = dir.join(format!(
        ".{}.new",
        dest.file_name().unwrap_or_default().to_string_lossy()
    ));
    let _ = fs::remove_file(&staged);
    fs::copy(src, &staged)?;
    set_executable(&staged)?;

    if cfg!(windows) {
        let old = dir.join(format!(
            "{}.old",
            dest.file_name().unwrap_or_default().to_string_lossy()
        ));
        let _ = fs::remove_file(&old);
        if dest.exists() {
            fs::rename(dest, &old)?;
        }
        if let Err(e) = fs::rename(&staged, dest) {
            // Put the original back rather than leaving nothing installed.
            let _ = fs::rename(&old, dest);
            return Err(e.into());
        }
        // Best effort: the running image may still hold this open.
        let _ = fs::remove_file(&old);
    } else {
        fs::rename(&staged, dest)?;
    }
    Ok(())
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

// ── Temp dir ─────────────────────────────────────────────────────────────────

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Result<Self> {
        let base = std::env::temp_dir().join(format!("ticketry-update-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base)
            .with_context(|| format!("could not create temp dir {}", base.display()))?;
        Ok(Self(base))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_for_maps_every_published_platform() {
        assert_eq!(
            target_for("linux", "x86_64"),
            Some("x86_64-unknown-linux-gnu")
        );
        assert_eq!(
            target_for("linux", "aarch64"),
            Some("aarch64-unknown-linux-gnu")
        );
        assert_eq!(target_for("macos", "x86_64"), Some("x86_64-apple-darwin"));
        assert_eq!(target_for("macos", "aarch64"), Some("aarch64-apple-darwin"));
        assert_eq!(
            target_for("windows", "x86_64"),
            Some("x86_64-pc-windows-msvc")
        );
    }

    #[test]
    fn target_for_rejects_unpublished_platforms() {
        assert_eq!(target_for("freebsd", "x86_64"), None);
        assert_eq!(target_for("linux", "riscv64"), None);
    }

    #[test]
    fn detect_target_resolves_on_this_machine() {
        // The test suite only runs on platforms we publish for, so this must
        // resolve — a None here means the release matrix and this map drifted.
        assert!(detect_target().is_some());
    }

    #[test]
    fn tag_parsed_from_release_redirect() {
        assert_eq!(
            tag_from_release_url("https://github.com/o/r/releases/tag/v1.2.3"),
            Some("v1.2.3")
        );
        assert_eq!(
            tag_from_release_url("https://github.com/o/r/releases/tag/v1.2.3?foo=1"),
            Some("v1.2.3")
        );
    }

    #[test]
    fn tag_parsing_rejects_non_release_urls() {
        assert_eq!(
            tag_from_release_url("https://github.com/o/r/releases"),
            None
        );
        assert_eq!(
            tag_from_release_url("https://github.com/o/r/releases/tag/"),
            None
        );
        assert_eq!(tag_from_release_url(""), None);
    }

    #[test]
    fn version_ordering() {
        assert_eq!(compare_versions("0.1.0", "0.1.0"), Ordering::Equal);
        assert_eq!(compare_versions("0.1.0", "0.2.0"), Ordering::Less);
        assert_eq!(compare_versions("0.2.0", "0.1.9"), Ordering::Greater);
        assert_eq!(compare_versions("1.0.0", "0.9.9"), Ordering::Greater);
        // 10 must sort above 9, which a lexicographic compare would get wrong.
        assert_eq!(compare_versions("0.10.0", "0.9.0"), Ordering::Greater);
    }

    #[test]
    fn version_ordering_handles_ragged_and_prerelease() {
        assert_eq!(compare_versions("0.1", "0.1.0"), Ordering::Equal);
        assert_eq!(compare_versions("0.1.0", "0.1.1"), Ordering::Less);
        assert_eq!(compare_versions("0.2.0-rc1", "0.2.0"), Ordering::Equal);
    }

    #[test]
    fn normalize_tag_adds_missing_v() {
        assert_eq!(normalize_tag("0.2.0"), "v0.2.0");
        assert_eq!(normalize_tag("v0.2.0"), "v0.2.0");
    }

    #[test]
    fn asset_names_match_the_release_workflow() {
        assert_eq!(
            asset_name("ticketry", "v0.1.0", "x86_64-unknown-linux-gnu"),
            "ticketry-v0.1.0-x86_64-unknown-linux-gnu.tar.gz"
        );
        assert_eq!(
            asset_name("ticketry-mcp", "v0.1.0", "x86_64-pc-windows-msvc"),
            "ticketry-mcp-v0.1.0-x86_64-pc-windows-msvc.exe"
        );
    }

    #[test]
    fn sha_lookup_reads_sha256sum_output() {
        let sums = "abc123  ticketry-v0.1.0-x86_64-unknown-linux-gnu.tar.gz\n\
                    def456  ticketry-mcp-v0.1.0-x86_64-unknown-linux-gnu.tar.gz\n";
        assert_eq!(
            sha_for(sums, "ticketry-v0.1.0-x86_64-unknown-linux-gnu.tar.gz"),
            Some("abc123")
        );
        assert_eq!(
            sha_for(sums, "ticketry-mcp-v0.1.0-x86_64-unknown-linux-gnu.tar.gz"),
            Some("def456")
        );
        assert_eq!(sha_for(sums, "nope.tar.gz"), None);
    }

    #[test]
    fn sha_lookup_handles_binary_mode_star_prefix() {
        let sums = "abc123 *ticketry-v0.1.0-x86_64-pc-windows-msvc.exe\n";
        assert_eq!(
            sha_for(sums, "ticketry-v0.1.0-x86_64-pc-windows-msvc.exe"),
            Some("abc123")
        );
    }

    #[test]
    fn sha_lookup_does_not_match_on_prefix() {
        // "ticketry-..." must not satisfy a lookup for "ticketry-mcp-...".
        let sums = "abc123  ticketry-v0.1.0-x86_64-unknown-linux-gnu.tar.gz\n";
        assert_eq!(
            sha_for(sums, "ticketry-mcp-v0.1.0-x86_64-unknown-linux-gnu.tar.gz"),
            None
        );
    }

    #[test]
    fn sha256_matches_known_vector() {
        let dir = std::env::temp_dir().join("ticketry-update-sha-test");
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("abc.txt");
        fs::write(&f, b"abc").unwrap();
        assert_eq!(
            sha256_file(&f).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_binary_swaps_contents_and_sets_mode() {
        let dir = std::env::temp_dir().join("ticketry-update-replace-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("new-bin");
        let dest = dir.join("installed");
        fs::write(&src, b"new contents").unwrap();
        fs::write(&dest, b"old contents").unwrap();

        replace_binary(&src, &dest).unwrap();

        assert_eq!(fs::read(&dest).unwrap(), b"new contents");
        // The staging file must not be left behind.
        assert!(!dir.join(".installed.new").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&dest).unwrap().permissions().mode() & 0o777,
                0o755
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn temp_dir_is_removed_on_drop() {
        let path = {
            let tmp = TempDir::new().unwrap();
            let p = tmp.path().to_path_buf();
            assert!(p.exists());
            p
        };
        assert!(!path.exists());
    }
}
