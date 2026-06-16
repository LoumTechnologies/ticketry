---
id: bff4c0b9-9384-4a49-9717-4eae54908c3a
slug: task-100
status: done
title: 'ticketry agents command: render ticket types and field schemas from config'
assignee: Silas Brooks
relations:
  contains:
  - 8c7cda35-7952-4921-9763-7f5590b7ae02
depends_on:
- 42f3b00a-521a-4457-800f-01b75b41321a
- 4959752f-529c-4987-9e6f-9d87e108ed63
- 7923bd6c-44f1-447f-9cc6-2c302c4c6695
created_at: 2026-06-14T12:45:08.177910Z
updated_at: 2026-06-14T12:45:08.177910Z
preferred-model: sonnet
---

Implement `ticketry agents` command that generates a Markdown section describing the repo's configured ticket types, field schemas, hierarchy rules, and relations. Output is deterministic — same config always produces identical output (stable sort order, no timestamps).

Output is a self-contained Markdown block suitable for inclusion in or appending to `AGENTS.md`. It does not replace the entire file — it generates a section that an agent or human can paste/include.

Per-type output format:
```
### Epic (`epic-N`)
**Required fields:** owner (string), component (one of: api, ui, infra)
**Optional fields:** priority, points
**Allowed children:** task, story — not epic
**Relations:** contains → task, story (many-to-many)
```

Stability guarantee: output is sorted by type name, then field name. No runtime timestamps. Given identical `.ticketry.toml`, identical output byte-for-byte.

## Acceptance Criteria

- [ ] `ticketry agents` prints a Markdown section to stdout
- [ ] Output includes one subsection per configured ticket type
- [ ] Required vs optional fields are clearly distinguished
- [ ] `allowed_children` and relations are included with type names
- [ ] Output is byte-for-byte identical across invocations with same config
- [ ] No `[[ticket_types]]` configured → minimal output noting default behavior
- [ ] `ticketry agents --output AGENTS.md` appends or replaces a delimited section in the file
