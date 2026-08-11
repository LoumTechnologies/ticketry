---
id: cbca1a5c-1660-44f5-bc9a-0571a1319978
slug: task-192
status: done
title: Make ticketry easy to download and install for the public launch
created_at: 2026-08-11T14:49:14.084263898Z
updated_at: 2026-08-11T15:00:58.450370399Z
---

Every install entry point pointed at `loumtech/ticketry`, but the repository is
`LoumTechnologies/ticketry`. The advertised one-liner 404s. Fixed in
`install.sh`, `install.ps1`, `README.md`, `docs/getting-started.md`, and the
release-notes template.

Beyond the URL, the installers were made safe and self-explanatory:

- **Checksums.** The release job now publishes `SHA256SUMS`; both installers
  fetch it and verify every archive before writing to disk. A tampered download
  aborts with a diff of expected vs. actual and installs nothing.
- **Actionable failures.** "Could not determine latest release tag" became a
  message naming the releases page and the `cargo install --git` fallback.
  A missing per-platform asset reports the same.
- **Rate limits.** Version resolution follows the `releases/latest` redirect
  instead of `api.github.com`, which is capped at 60 requests/hour per IP.
- **Post-install check.** The installer runs `ticketry --version` and fails
  loudly if the binary does not execute, rather than reporting success.
- **Arch coverage.** Linux `arm64`/`amd64` uname spellings are accepted;
  Windows ARM64 is detected and told it is getting the emulated x64 build.
- **Next steps.** Both scripts end with `init` / `new` / `list` and the
  `mcp-setup` pointer.

The first release is tagged from the workspace version (`v0.1.0`) instead of
bumping a phantom `v0.0.0` to `v0.0.1`.

Verified end to end against a simulated release served locally: happy path,
checksum mismatch, missing asset, absent `SHA256SUMS`, and no-releases-yet.
