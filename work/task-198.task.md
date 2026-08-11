---
id: e9d35d23-6717-4f8a-bf8c-ae70d1ac327f
slug: task-198
status: done
title: 'Release never publishes: macos-13 x86_64-apple-darwin job is never scheduled'
created_at: 2026-08-11T21:08:41.230876548Z
updated_at: 2026-08-11T21:09:05.050150977Z
---

task-193 fixed the two release builds that *failed*. It missed a third blocker
that never failed — it hung.

`Build x86_64-apple-darwin` runs on `macos-13`, and that label is not
schedulable for this account. Evidence from run 29416586210 (2026-07-15):

```
name: Build x86_64-apple-darwin   labels: ["macos-13"]
created_at:   2026-07-15T12:47:49Z
completed_at: 2026-07-16T12:47:50Z   <- exactly 24h later
conclusion:   cancelled     runner_id: 0     steps: none
```

No runner is ever assigned, the job sits for GitHub's 24-hour queue limit, and
is auto-cancelled. `Create GitHub Release` (`needs: build`) is then **skipped**,
so no release is published. The current run 31529553397 is repeating this now,
75+ minutes queued with `runner_id: 0`.

It was missed because the diagnosis used `get_job_logs failed_only=true`, which
reports jobs that *failed*. A job that hangs and is cancelled has no logs and no
failure, so it never appeared.

## Fixes

**Schedule the job somewhere it can run.** `x86_64-apple-darwin` moves to
`macos-14`. Apple's SDK carries both architectures, so an arm64 runner
cross-compiles the x86_64 binary; it just cannot execute it, so a new
`no_smoke: true` matrix flag skips the `--version` smoke test for that entry
only (joining the existing `use_cross` exemption).

**Make a missing platform loud.** The release job now verifies all 5 targets ×
2 binaries are present before publishing, and fails with
`::error::N release asset(s) missing` otherwise. Previously a silently absent
platform would either skip the release with no explanation, or — once builds
started succeeding — publish a partial release where `install.sh` 404s for
those users with nothing upstream indicating a problem.

Verified by extracting the check from the workflow and running it: exits 0 on a
complete asset set, exits 1 naming both missing files when the x86_64 macOS
assets are removed.

The macOS and Windows builds themselves cannot be exercised from this Linux
environment; the next release run after merge is the proof.
