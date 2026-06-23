---
id: cb054832-a88a-4273-8238-d50e310a9f3f
slug: task-127
status: todo
title: 'Bug: ''new -m'' writes legacy milestones frontmatter the index won''t link'
relations:
  contains:
  - dc58e10a-68a6-4e9f-b264-edf3e8b3a8db
created_at: 2026-06-23T14:15:45.370692Z
updated_at: 2026-06-23T14:15:45.370692Z
---


## Context

`ticketry new -m <milestone>` writes milestone membership as a top-level
`milestones:` list in the frontmatter:

```yaml
milestones:
- milestone-20
```

But the indexer joins milestone membership on the `relations.contains` mapping
(`relations: { contains: [<milestone-uuid>] }`). So tickets created with `-m`
are **silently not linked**: `milestone show` reports "(no tickets)" and a
`MILESTONE_MIGRATION` health warning appears. The create command emits a format
its own indexer rejects. Discovered while dogfooding the [[[milestone-20](../work/milestone-20.task.md)]] plan —
every ticket required manual frontmatter migration before membership worked.

## Approach

Make `ticketry new -m` (and any other writer) emit the canonical
`relations.contains` form referencing the milestone UUID. Audit `--parent` and
`--depends-on` writers for the same legacy/canonical split.

## Acceptance

- `ticketry new "t" -m <slug>` produces `relations.contains: [<uuid>]`.
- The new ticket appears in `ticketry milestone show <milestone>` immediately
  after `ticketry index`, with no `MILESTONE_MIGRATION` warning.
- Related: silent-failure class — see [[[task-124](../work/task-124.task.md)]].
