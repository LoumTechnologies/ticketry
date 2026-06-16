---
id: f4646ad5-3cb3-4ed8-8f13-a93e92f296c9
slug: task-118
status: done
title: Document path vs full_path semantics across CLI and MCP
depends_on:
- 1640fabe-b0a5-489f-98b6-9ed905ee1d62
- c0c1481d-9cfc-4641-8458-0d2bc7d15da0
- f728e34f-f65a-43bc-9729-2bc61fe7096d
- addce55c-c24a-4251-b41d-840c9781b8c9
created_at: 2026-06-16T22:41:46.010302891Z
updated_at: 2026-06-16T22:41:46.010302891Z
---

## Summary

After [task-113](task-113.task.md)–[task-117](task-117.task.md), path fields appear across CLI
list/show/thread and MCP list/get/thread. Document the consistent semantics so agents don't
have to guess.

## Terminology (target state)

| Name | Meaning | Example |
|---|---|---|
| `path` | Repo-relative file location | `work/task-49.task.md` |
| `full_path` | Absolute filesystem path | `/home/user/src/ticketry/work/task-49.task.md` |
| `file` | Legacy alias for absolute (`show --plain`, colored `File:`) | same as `full_path` |

Note: MCP `get_ticket` still serializes serde `path` as absolute until a future deprecation
ticket removes it.

## Implementation

Update docs:

1. `docs/getting-started.md` — short "Path fields" subsection after custom columns
2. `AGENTS.md` / `crates/ticketry-cli/src/agents_template.md` — one-liner for agents
3. MCP tool descriptions in `crates/ticketry-mcp/src/tools.rs` if fields are added there

## Acceptance criteria

- [x] `path` vs `full_path` semantics documented in getting-started
- [x] AGENTS.md mentions both fields and where they appear
- [x] Legacy `file` / `file_path` aliases called out where they still exist