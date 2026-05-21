# Spec: Indexing Behavior

## Overview

This document specifies how the ticketry indexer reads ticket files and populates
the SQLite index. Requirements use RFC 2119 keywords (MUST, MUST NOT, SHOULD, MAY).

---

## Definitions

- **Work directory**: the `work/` subdirectory of a git worktree root.
- **Active worktree**: a branch that is checked out at a path on the local filesystem
  (the main worktree or any linked worktree created with `git worktree add`).
- **Inactive branch**: a local branch that does not have an active worktree.
- **Committed content**: ticket files reachable via `git show <branch>:<path>`.
- **Uncommitted changes**: modifications to tracked files, newly created untracked
  files, or staged-but-not-committed files present on the filesystem.

---

## Requirements

### R-IDX-1 — Current branch indexed on every invocation

Every CLI command and MCP tool invocation MUST trigger a reindex of the current
branch before returning results.

### R-IDX-2 — Uncommitted changes visible for active worktrees

GIVEN a branch is checked out in an active worktree,  
WHEN the indexer runs for that branch,  
THEN it MUST read ticket files directly from the filesystem (not from git objects),  
so that uncommitted changes — including new, modified, moved, and deleted files —
are reflected in query results without requiring a commit.

### R-IDX-3 — Inactive branches indexed from committed content only

GIVEN a branch does NOT have an active worktree,  
WHEN the indexer runs for that branch (e.g. during `ticketry sync`),  
THEN it MUST read ticket files from git objects (`git show <branch>:<path>`).  
Uncommitted changes on that branch are not accessible and MUST NOT be assumed
to be present in the index.

### R-IDX-4 — Index cleared before reindex

WHEN a branch is reindexed, all previously stored index entries for that branch
MUST be deleted before new entries are written, so stale tickets (e.g. from
deleted files) do not persist in the index.

### R-IDX-5 — Parse errors do not abort indexing

GIVEN one or more ticket files are malformed,  
WHEN the indexer processes those files,  
THEN it MUST skip the malformed files with a warning and MUST NOT abort
indexing of the remaining files.

### R-IDX-6 — All active worktrees synced by `sync`

WHEN `ticketry sync` is run,  
THEN it MUST index every local branch,  
applying R-IDX-2 for branches with active worktrees  
and R-IDX-3 for all others.
