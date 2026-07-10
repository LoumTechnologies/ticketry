---
id: c9d1b192-bdeb-4b4c-a5b2-9bf65418c54d
slug: task-176
status: todo
title: 'dedup_by_branch: stale seen-indices keep foreign copy and drop the current-branch copy'
relations:
  contains:
  - 3a1d12f3-58ad-4d84-b875-9617057dde9b
created_at: 2026-07-10T01:39:17.461546Z
updated_at: 2026-07-10T03:15:41.230369Z
preferred-model: sonnet
---

**Severity: medium-high. Verdict: CONFIRMED (algorithm simulated).**

After `tickets.remove(prev_idx)`, every index stored in `seen` beyond
`prev_idx` is off by one; only the current id's entry is patched.
Simulated input `[A@feature, B@feature, A@main, B@main]` on branch
`main` returns `[B@feature, A@main]` — B's current-branch copy is
dropped and the stale foreign copy kept. Duplicates interleave exactly
this way under `-S` sorts on fields that diverge across branches
(status, updated_at), which is the normal divergence case; the default
`ORDER BY t.id`/`t.slug` masks it because same-id rows sort adjacent.

**Fix sketch:** dedup via a keyed map (id → best copy, preferring
current branch) and rebuild the vec in one pass instead of in-place
removal with cached indices.

Related: [task-146](task-146.task.md) (MCP omits dedup entirely) — fixing
this first avoids porting the buggy version there.

**Where:** `crates/ticketry-cli/src/commands/list.rs:719`.
