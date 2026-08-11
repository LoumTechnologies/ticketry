---
id: 55e75595-5651-466e-a422-d5f0e31a1122
slug: task-195
status: done
title: Add ticketry update self-update subcommand
created_at: 2026-08-11T15:50:04.589306817Z
updated_at: 2026-08-11T15:50:32.610544570Z
---

Users had no upgrade path other than re-running the install script. Adds
`ticketry update`, which resolves the latest release, verifies it, and replaces
`ticketry` and `ticketry-mcp` in place.

```
ticketry update              # install the latest release
ticketry update --check      # report only, install nothing
ticketry update --tag v0.2.0 # pin a release (downgrades allowed)
ticketry update --dry-run    # download and verify, write nothing
ticketry update --force      # reinstall when already current
```

## Offline guarantee

The README advertises ticketry as fully offline, and that claim is why `git2`'s
network transports could be dropped in task-193. So `update` runs **only** when
invoked directly — no background version check, no telemetry. The README bullet
is reworded to state the exception precisely rather than quietly becoming false.

## No TLS stack

Downloads shell out to `curl`; extraction uses the system `tar`. Linking an HTTP
client would pull a TLS stack — rustls needs ring or aws-lc-rs, native-tls needs
openssl — and native code in the dependency graph is exactly what kept the
release matrix broken across 15 runs. `curl` is present on macOS, effectively
every Linux, and Windows 10 1803+. The only new crate is `sha2`, pure Rust: six
tiny transitive deps, no C. `cargo tree` confirms openssl-sys, ring, aws-lc-sys,
and native-tls are absent from every target.

## Safety

- Every binary is downloaded and checksum-verified **before** any is replaced,
  so a mid-run failure cannot leave a half-updated install.
- Replacement stages into the destination directory and finishes with a
  same-filesystem rename, which is atomic — a crash cannot truncate a binary.
- Unix renames over the running image (the process keeps the old inode);
  Windows moves the locked image aside first and restores it if the swap fails.
- The install directory is probed for writability up front, so a
  `/usr/local/bin` install fails with an actionable message before downloading.
- `--tag` rather than `--version`, so it cannot be mistaken for the top-level
  `ticketry --version`. `--version` remains a hidden alias.

## Testing

15 unit tests (target mapping, tag parsing, version ordering including 0.10 >
0.9, checksum lookup incl. prefix-collision, atomic replace) and 8 integration
tests that run the real binary end to end against a `file://` release via
`TICKETRY_UPDATE_BASE_URL`: self-replacement, MCP updated alongside, MCP skipped
when absent, tampered download rejected with the install untouched, missing
asset, dry-run, check, and already-current.
