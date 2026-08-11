---
id: 15dc414a-9ccc-4b56-8811-e2bd5608843f
slug: task-193
status: done
title: 'Release workflow has never produced a build: openssl-sys and advapi32 link failures'
created_at: 2026-08-11T14:54:13.636310545Z
updated_at: 2026-08-11T14:54:31.165557409Z
---

The Release workflow has failed on all 15 runs since 2026-06-16, so no tag and
no GitHub Release has ever been published. `install.sh` resolves its download
URL from `releases/latest`, so installation could never have worked.

Two independent failures, both from `git2`'s default features:

- **aarch64-unknown-linux-gnu** (cross): `openssl-sys` build script aborts with
  "Could not find directory of OpenSSL installation". The `https` feature pulls
  in openssl-sys, which cannot cross-compile without a target sysroot.
- **x86_64-pc-windows-msvc**: `LNK1120: 11 unresolved externals` —
  `GetNamedSecurityInfoW`, `RegCloseKey`, `RegOpenKeyExW`, `RegQueryValueExW`,
  and seven `Crypt*` symbols. All live in `advapi32.lib`, which
  libgit2-sys 0.17 does not link.

Fix: ticketry only ever opens local repositories (`Repository`, `BranchType` —
no remotes, matching the "fully offline" guarantee), so `git2` is switched to
`default-features = false`. That drops openssl-sys and libssh2-sys from every
target. git2 is also upgraded 0.19 → 0.21, bringing libgit2-sys 0.18.7, which
does link `advapi32`.

One API change absorbed: `TreeEntry::name()` returns `Result` rather than
`Option` in git2 0.21.
