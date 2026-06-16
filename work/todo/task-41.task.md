---
id: 37bc7ecd-e1eb-437a-a022-26f92c82eaef
slug: task-41
status: done
title: 'ticketry-meta: shared library crate that reads ticket metadata from a .task.md / .milestone.md file path'
relations:
  contains:
  - b6f14ee8-15f7-4f27-ad87-786b1e2aab20
created_at: 2026-05-21T11:16:30.781249127Z
updated_at: 2026-06-06T11:54:13.353001Z
---

Added `crates/ticketry-meta`, a lightweight library (serde + serde_yaml + chrono only)
for reading ticket frontmatter from `.task.md` and `.milestone.md` file paths. Public API:
`is_ticket_path`, `read_meta`, `parse_meta`, `split_frontmatter`, and the `TicketMeta` struct
with all standard frontmatter fields plus `extra` for custom YAML keys. Ten integration tests
cover parsing, slug fallback, relations, milestones, file I/O, and JSON serialization.
