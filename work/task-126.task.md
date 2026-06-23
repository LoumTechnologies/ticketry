---
id: e86686c4-5d57-4441-a53f-6e01cfcedea3
slug: task-126
status: todo
title: 'ticketry plan apply: declarative batch ticket+dep graph'
relations:
  contains:
  - dc58e10a-68a6-4e9f-b264-edf3e8b3a8db
depends_on:
- 942da9a9-d18e-43b2-abfc-c2daeb7b6912
- 9ca27cd1-dfaf-4ca2-9111-ddd58e244ac6
created_at: 2026-06-23T13:34:06.829632Z
updated_at: 2026-06-23T13:34:06.829632Z
---

## Context

Planning a milestone is inherently a graph — a milestone, N tickets, and
dependencies among them — but the CLI forces one-ticket-at-a-time creation, and
`--depends-on` must reference slugs that don't exist until creation. During this
very session the milestone "Agent-facing CLI surface" required creating [task-120](../work/task-120.task.md)
and [task-122](../work/task-122.task.md) first so [task-126](../work/task-126.task.md) could depend on them, with manual ordering. This
is the structural fix; the other tickets are mitigations of the imperative path.

## Approach

Add `ticketry plan apply <plan.yaml>` that creates a milestone + tickets +
dependency edges atomically. Tickets are referenced by local alias; ticketry
assigns real slugs and wires the graph in one transaction:

```yaml
milestone: Agent-facing CLI surface
tickets:
  - alias: triage
    title: Triage incoming
  - alias: fix
    title: Fix the thing
    depends_on: [triage]
```

Reuses body-at-creation ([[[task-120](../work/task-120.task.md)]]) and emits a machine-readable result map
of alias→{id,slug} ([[[task-122](../work/task-122.task.md)]]).

## Acceptance

- One invocation creates the milestone, all tickets, and all dep edges.
- `depends_on` references local aliases; forward references are allowed.
- Failure is atomic (no partial graph) and `--json` reports alias→slug,path.
