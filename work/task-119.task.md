---
id: 74be79ee-f8f6-4fcf-9943-f5c843ab88b8
slug: task-119
status: in-progress
title: 'ticketry commits: detect and mention git worktree checkout status for branches shown in output (or note absence of worktree)'
assignee: Grok
created_at: 2026-06-16T23:05:26.781828870Z
updated_at: 2026-06-16T23:05:26.781828870Z
---

## Goal
Enhance `ticketry commits <slug>` (and multi-ticket) so that when it displays branches that contain relevant commits (especially unmerged side branches in the graph and summary), it indicates whether that branch is currently checked out in a git worktree (and the path), or explicitly notes that there is no active git worktree for the branch.

This helps users who maintain multiple active branches via `git worktree add` (e.g. one per open ticket) quickly see "the changes for this ticket are materialized at <path>" vs "that branch is not currently checked out anywhere locally".

## Background (existing worktree support)
- `ticketry_core::git::list_worktrees(&repo_root)` → `HashMap<String, PathBuf>` (branch name → worktree root path). Already used by sync, index, TUI watcher.
- Indexing spec (docs/specs/indexing.md) and branch-awareness spec (docs/specs/branch-awareness.md) treat "active worktree" branches specially (read from FS for uncommitted changes) vs inactive branches (committed content only).
- `commits` command (crates/ticketry-cli/src/commands/commits.rs + core find_ fns) already:
  - walks full history with `--graph --all`
  - labels unmerged branch tips + bottom summary of unmerged branches (using `branch_refs()` helper that extracts local side branches from commit `refs`).
  - has `--plain` for scripts + rich colored graph output.
- No current worktree annotation in commits output.

## Requirements
- R-COMMITS-WT-1: In default (rich) output, every time a local branch name is shown as a tip label above an unmerged commit (e.g. "feature-foo (2 commits not yet merged to master)"), append explicit worktree info: either the path if active, or "[no worktree]" (or similar) if the branch has no linked worktree.
- R-COMMITS-WT-2: In the bottom unmerged-branches summary, annotate each listed branch with its worktree status.
- R-COMMITS-WT-3: Support `--plain` output: include equivalent info in a stable, parseable form (e.g. additional lines or fields after the commit list, or extend the per-commit? but prefer summary since branches are aggregate). Keep existing plain keys stable; append new keys.
- R-COMMITS-WT-4: Only surface local branches (same filter as today: skip mainline, origin/, tags). Main branch itself is usually active but we focus on the "certain branches" surfaced by the command (the ones carrying the ticket commits in graph).
- R-COMMITS-WT-5: Worktree lookup is best-effort (ignore errors, default to empty map). Paths shown exactly as `git worktree list --porcelain` reports them.
- R-COMMITS-WT-6: No new CLI flags; behavior is always-on when branches are displayed. `-b` / `-M` still work as before (they affect resolution/graph context).
- R-COMMITS-WT-7: Docs updated (docs/commits.md) with explanation + example snippets (plain + rich). Since exedocs, the `.t` test expectations will need refresh (plain output changes will require updating test blocks).
- R-COMMITS-WT-8: (stretch) Consider exposing via MCP `find_ticket_commits` response if it already returns branch info; otherwise defer (user asked for `ticketry commits`).

## Non-goals
- Do not change the underlying `find_ticket_commits*` / CommitInfo — branch extraction stays in CLI layer for display.
- Do not auto-create worktrees.
- Do not filter or alter which commits/branches are shown based on worktree presence.
- Not responsible for full branch-awareness in commits (that's separate from branch-states on tickets themselves).

## Implementation sketch
1. In `crates/ticketry-cli/src/commands/commits.rs`:
   - After `let (repo_root, _, db, current_branch) = super::open_db()?;`
     add:
     `let worktrees: std::collections::HashMap<String, std::path::PathBuf> = ticketry_core::git::list_worktrees(&repo_root).unwrap_or_default();`
   - Add helper:
     ```rust
     fn format_branch_with_worktree(b: &str, wts: &std::collections::HashMap<String, std::path::PathBuf>) -> String {
         match wts.get(b) {
             Some(p) => format!("{} [worktree: {}]", b, p.display()),
             None => format!("{} [no worktree]", b),
         }
     }
     ```
   - In the tip-label block (around lines 293-326): when building `joined` or `text`, map names through the formatter (or format individually). For the count line too.
   - In bottom summary loop (371-378): use the formatter for the branch part.
   - For `--plain`:
     - After printing commits (or when emitting unmerged info), if !unmerged.is_empty(), emit lines such as:
       `unmerged_branch: <name>  count:<n>  worktree:<path or "">`
     - Or a single `branches:` block. Prefer simple `key: value` lines for easy parsing. Keep existing `commit_count:` etc first.
   - Update any internal `names` / `joined` usage to preserve original branch for counts, format only for display.
   - Add unit test for the new formatter (similar to existing branch_refs tests).

2. Core: no changes needed (list_worktrees already public in ticketry_core::git). If we later want CommitInfo enriched with worktree at discovery time, we can, but display-time is sufficient and keeps git history walk pure.

3. Update documentation:
   - Edit `docs/commits.md`: add a section "Worktree status for branches" (after Options or Cross-references). Show before/after style for a branch label and the summary. Include a `--plain` example snippet that exercises the new keys (use `(re)` for paths).
   - Run the exedocs flow to regenerate `docs/commits.t` (and optionally GIF if visual changes warrant; the branch labels may change layout slightly).
   - `exedocs init` if adding the doc permanently (but it is pre-existing).

4. Dogfooding / meta:
   - This very ticket ([task-119](../work/task-119.task.md)) will be used to track the work.
   - After code changes: `git commit -m "task-119: ..."`
   - Use `ticketry commits task-119` during development to verify (and it will itself demonstrate the feature once branches are involved).
   - Consider a demo worktree in tests/_setup.sh or docs if needed for cram, but prefer synthetic git repos in unit tests where possible. Existing commits tests in core use temp git repos without worktrees — the new annotations will be " [no worktree]" in those cases, which is fine for existing tests if they don't assert exact branch labels.

5. Edge cases to handle:
   - Detached HEAD worktrees (currently omitted by list_worktrees — fine, treat as no named branch worktree).
   - Branch present in multiple? (git prevents; map is 1:1).
   - Very long paths: truncation? No, let it wrap or be long (users expect full path).
   - Current branch (master) usually has worktree; side feature branches often do or don't.
   - When using `--no-merges` or limited `-n`, unmerged counts/labels still reflect what is shown.
   - If no unmerged branches at all (everything merged), no extra annotations emitted — correct.

6. Verification steps (after impl):
   - `cargo test --package ticketry-cli --test '*' -- commands::commits` (unit) + full workspace.
   - `cargo run --bin ticketry -- commits task-119 --plain`
   - Create a temp worktree in a demo: `git worktree add /tmp/wt-demo some-branch; just run commits <slug> ; git worktree remove ...`
   - `exedocs check docs/commits.md` (or `just docs` which does cram).
   - `ticketry index` after any manual ticket edits (this file).
   - Review output for both " [worktree: ...]" and " [no worktree]".

## Open questions (resolve before or during impl)
- Exact phrasing: "[worktree: /path]" vs " (worktree at /path)" vs " ✓ /path" ? Prefer bracketed to keep it scannable and not collide with the "(N commits...)" parens. User request says "mention that" — explicit is good.
- Include main branch worktree status in header? ("on master [worktree: /home/... ]") — maybe nice-to-have, low priority.
- Should plain output always emit a `worktree_branches:` summary even if zero unmerged? Defer to "only when there is branch info to report".
- Impact on GIF? The commits.gif shows graph; new labels may make lines longer. Since `gif="..."` blocks are visual-only (no cram assertion), we can re-record with `exedocs run --force` later if desired. Do not block on GIF for this task.

## Plan execution (use this ticket)
- Break into small commits if needed, each referencing [task-119](../work/task-119.task.md).
- Use `ticketry thread`? Not necessary for solo planning; body edits + commits are the "thread".
- After merge/land, move to done.

(Plan written 2026-06-16 by agent using ticketry dogfood.)
