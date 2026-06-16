# Workflow Automations (`[[workflow.automations]]`)

Automations are **reactive** workflow rules. After a ticket mutation succeeds,
each automation whose trigger matches the change — and whose optional condition
holds — applies a follow-on action. Automations *extend* a mutation; unlike
rules, they never block it.

This document is the schema reference for the `[[workflow.automations]]` TOML
table and the matching `Automation` type in `ticketry-core::config`.

## Where it lives

Automations are an array-of-tables under the shared `[workflow]` table in
`.ticketry.toml`:

```toml
[[workflow.automations]]
code = "auto-close-parent"
when = { status_becomes = "done" }
then = { on = "parent", set_status = "done" }
```

The `[workflow]` table is optional. A config with no `[workflow]` table — or
with `[workflow]` present but no `automations` — loads cleanly with an empty
automation list.

## Anatomy of an automation

| Field       | Required | Meaning                                                       |
|-------------|----------|--------------------------------------------------------------|
| `code`      | yes      | Stable identifier, used in diagnostics and loop detection.   |
| `when`      | yes      | The event trigger. Exactly one shape (see below).            |
| `condition` | no       | A filter on the mutated ticket. Same vocabulary as rules.    |
| `then`      | yes      | The follow-on action. Exactly one shape (see below).         |

All four are validated at config-load time. The `Automation` struct uses
`#[serde(deny_unknown_fields)]`, and each of `when` / `condition` / `then` is an
untagged enum, so any unrecognized key or malformed shape is a load error rather
than a silent no-op.

## Triggers (`when`)

A trigger fires when a mutation produces the described change.

### `status_becomes`

Fires when the ticket's status transitions to the given value.

```toml
when = { status_becomes = "done" }
```

### `field` + `becomes`

Fires when an arbitrary frontmatter field is set to a specific value. The value
is a TOML value (string, integer, bool, etc.).

```toml
when = { field = "priority", becomes = "p0" }
```

### `field` + `becomes_present`

Fires when a field transitions from absent to present (regardless of value).

```toml
when = { field = "assignee", becomes_present = true }
```

## Conditions (`condition`, optional)

A condition is an additional filter evaluated against the mutated ticket's
current state. It uses the **same vocabulary as rule conditions**. If omitted,
the automation fires whenever its trigger matches.

### `status`

```toml
condition = { status = "todo" }
```

### `field` + `eq`

```toml
condition = { field = "team", eq = "backend" }
```

### `field` + `present`

```toml
condition = { field = "assignee", present = true }
```

## Actions (`then`)

An action mutates a target ticket. The `on` key selects the target; when omitted
it defaults to the **current** (just-mutated) ticket.

### Targets (`on`)

| `on`               | Target                                                        |
|--------------------|--------------------------------------------------------------|
| *(omitted)* / `current` | The ticket that was just mutated.                       |
| `parent`           | The parent ticket.                                           |
| `dependents`       | Every ticket that depends on the current one.               |
| `relation_sources` | Tickets referencing the current one via a named `relation`. |

These four targets cover every hardcoded auto-derive behavior in the engine
today (parent rollup, milestone rollup, dependent unblocking), so [task-86](../work/task-86.task.md) can
migrate that logic into config without losing coverage.

### `set_status`

```toml
then = { set_status = "done" }                       # current ticket
then = { on = "parent", set_status = "done" }        # parent
then = { on = "dependents", set_status = "todo" }    # all dependents
then = { on = "relation_sources", relation = "contains", set_status = "done" }
```

`relation` is required only when `on = "relation_sources"`; it names the relation
to follow (e.g. a milestone that `contains` the current ticket).

### `set_field`

```toml
then = { set_field = "triaged", value = true }                 # current ticket
then = { on = "parent", set_field = "needs_review", value = true }
```

## Worked use cases

The three behaviors below are exactly the hardcoded auto-derive rules in
`ticketry-core::db` today, re-expressed as automations.

### 1. Auto-close parent

When a child becomes `done`, close the parent. (The engine still enforces the
"all siblings done" precondition; the automation declares the intent and target.)

```toml
[[workflow.automations]]
code = "auto-close-parent"
when = { status_becomes = "done" }
then = { on = "parent", set_status = "done" }
```

### 2. Auto-close milestone

A milestone `contains` its tickets. When a contained ticket becomes `done`,
roll the completion up to the milestone via `relation_sources`.

```toml
[[workflow.automations]]
code = "auto-close-milestone"
when = { status_becomes = "done" }
then = { on = "relation_sources", relation = "contains", set_status = "done" }
```

### 3. Unblock dependents on done

When a ticket becomes `done`, move every ticket that depends on it to `todo` so
it surfaces in `ticketry list next`.

```toml
[[workflow.automations]]
code = "unblock-dependents"
when = { status_becomes = "done" }
condition = { status = "done" }
then = { on = "dependents", set_status = "todo" }
```

## Validation summary

- Unknown keys on an automation (e.g. a typo'd `condtion`) fail to load.
- A `when` / `condition` / `then` that matches no known shape fails to load.
- A missing `[workflow]` table is equivalent to no automations.

## Type mapping

The schema deserializes into `ticketry-core::config`:

| TOML                    | Rust type                          |
|-------------------------|------------------------------------|
| `[workflow]`            | `WorkflowConfig`                   |
| `[[workflow.automations]]` | `Vec<Automation>`               |
| `when`                  | `Trigger` (untagged enum)          |
| `condition`             | `Option<Condition>` (untagged enum)|
| `then`                  | `Action` (untagged enum)           |
| `on`                    | `Target` (snake_case enum)         |
