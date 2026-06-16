---
id: 845c130c-a5c3-43c3-9cf1-da960f975eac
slug: task-96
status: done
title: ticketry new --type <type> flag; default type from config
assignee: Silas Brooks
relations:
  contains:
  - 0fed1a32-c2ac-4c55-aba1-736941ad247c
depends_on:
- 01c93e17-38a4-4aba-a948-8e377b7a7864
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: haiku
---

Add `--type <type>` flag to `ticketry new`. When provided, sets `ticket_type` in the created ticket's frontmatter and uses that type's `prefix` for the slug instead of the global `id_prefix`.

If `--type` is omitted and a `default_type` is set in `[ticket]` config, use that. If neither is set, behavior is unchanged from today (no `ticket_type` field, global `id_prefix`).

Validate the type name against configured `[[ticket_types]]` at creation time — unknown type names error immediately.

MCP: `create_ticket` tool gains an optional `ticket_type` parameter with the same semantics.

## Acceptance Criteria

- [x] `ticketry new --type epic "My Epic"` creates a ticket with `ticket_type: epic` and slug `epic-N`
- [x] Unknown `--type` value produces a clear error listing valid types
- [x] Omitting `--type` with no `default_type` → behavior unchanged from today
- [x] `default_type` in config is used when `--type` is omitted
- [x] MCP `create_ticket` accepts optional `ticket_type` parameter
- [x] Slug counter is per-type-prefix (epic-1, epic-2 independent from [task-1](../work/done/task-1.task.md), [task-2](../work/done/task-2.task.md))

## Log

### Implementation Complete
- **Config changes (ticketry-core)**: Added `default_type: Option<String>` field to `TicketConfig` with `#[serde(default)]` for backward compatibility. Updated `Default` impl.
- **Slug generation (ticketry-core)**: Extended `Config::next_slug()` to accept optional `type_prefix: Option<&str>` parameter (4th arg), enabling per-type-prefix slug counters. All call sites updated.
- **CLI flag (ticketry-cli)**: Added `--type` flag to `NewArgs` struct. Validation logic: determine type from CLI flag, fallback to `config.ticket.default_type`, then `None`. Look up type config and extract its `prefix` for slug generation. Error on unknown type with list of valid types.
- **Parser (ticketry-core)**: Updated `new_ticket_content()` to accept `ticket_type: Option<&str>` parameter (9th arg). Sets `ticket_type` field in Frontmatter (previously always `None`).
- **MCP tool (ticketry-mcp)**: Added `ticket_type` optional parameter to `create_ticket` schema. Mirrors CLI logic: extract parameter, validate against configured types, pass to `next_slug()` and `new_ticket_content()`.
- **All call sites**: Updated 5 `next_slug()` calls (CLI new, CLI milestone, MCP create_ticket, MCP create_milestone, web) and 3 `new_ticket_content()` test calls to pass new parameters.
- **Manual smoke tests**: Verified per-type slug counters (epic-1, epic-2, [task-1](../work/done/task-1.task.md)), default_type fallback, invalid type error message, and backward compatibility (no ticket_type field when neither --type nor default_type set).
- **All checks**: `cargo build --workspace` ✓, `cargo test --workspace` ✓, `cargo clippy -- -D warnings` ✓, `cargo fmt --check` ✓
