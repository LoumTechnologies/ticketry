## Ticket Types

No `[[ticket_types]]` are configured in `.ticketry.toml`. Ticketry uses a single implicit ticket type (`task`) with the prefix `task`. All tickets share the same field schema (no per-type restrictions). To define custom types with hierarchy rules, relations, and field schemas, add `[[ticket_types]]` entries to `.ticketry.toml`.

## Workflow Rules

No workflow rules are configured.

## Automations

- `auto-close-milestone`: When status becomes `done` → set related status to `done`
- `auto-close-parent`: When status becomes `done` → set parent status to `done`
- `unblock-dependents`: When status becomes `done` → set dependent statuses to `todo`
