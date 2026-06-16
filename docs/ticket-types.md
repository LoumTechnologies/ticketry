# Ticket types (`[[ticket_types]]`)

This document is the authoritative design for the optional `[[ticket_types]]`
configuration in `.ticketry.toml`. It is the foundation for custom ticket
types, per-type field schemas, hierarchy rules, and the relations system
(tasks 91–96). The schema is parsed into `Vec<TicketTypeConfig>` in
`ticketry-core::config`.

## Goals

- Let a project declare its own ticket types (`epic`, `task`, `bug`, …), each
  with its own slug prefix.
- Describe the legal parent/child hierarchy between types.
- Describe named, many-to-many associations ("relations") between types.
- Attach a typed, validated field schema to each type.
- Stay **fully backward compatible**: a config with no `[[ticket_types]]`
  entries behaves exactly as ticketry does today.

## Backward compatibility

`ticket_types` is an optional array that defaults to empty:

```rust
#[serde(default)]
pub ticket_types: Vec<TicketTypeConfig>,
```

When the array is empty, ticketry uses its existing behavior: a single
implicit `task` type, using `ticket.id_prefix` for slugs and
`ticket.milestone_prefix` for milestones, with no hierarchy or field
restrictions. Existing configs load unchanged and emit no errors.

When at least one entry is present, those entries become the set of known
types. (Enforcement of hierarchy and field schemas is implemented in
downstream tasks; this task defines and parses the schema only.)

## Schema

### `[[ticket_types]]`

Each `[[ticket_types]]` entry defines one type.

| Key                | Type             | Required | Default | Meaning |
|--------------------|------------------|----------|---------|---------|
| `name`             | string           | yes      | —       | Type identifier, e.g. `"epic"`. Unique. |
| `prefix`           | string           | yes      | —       | Slug prefix, e.g. `"epic"` → `epic-1`. Replaces global `id_prefix` for this type. |
| `allowed_children` | list of strings  | no       | `[]`    | Type names that may point to this type via `parent_id`. |
| `allowed_parents`  | list of strings  | no       | `[]`    | Type names this type may point to via `parent_id`. |
| `relations`        | array of tables  | no       | `[]`    | Named many-to-many associations (see below). |
| `fields`           | array of tables  | no       | `[]`    | Per-type field schema (see below). |

Unknown keys are rejected at load time (`#[serde(deny_unknown_fields)]`), so a
typo such as `allowd_children` is a hard error rather than a silent no-op.

#### Hierarchy: `allowed_children` vs `allowed_parents`

`allowed_children` is the **authoritative** direction. Listing `"task"` under
an `epic`'s `allowed_children` means "a `task` may set its `parent_id` to an
`epic`." `allowed_parents` is the complement and is normally **derived** from
the other types' `allowed_children`. It may be specified explicitly for
clarity or to constrain a type independently. Enforcement only needs one
direction; the design keeps both so configs can be written from whichever
viewpoint reads best.

### `[[ticket_types.relations]]`

A relation is a named, many-to-many association between ticket types that is
not a parent/child link (e.g. an epic "contains" tasks, a bug "blocks" a
task).

| Key            | Type            | Required | Default          | Meaning |
|----------------|-----------------|----------|------------------|---------|
| `name`         | string          | yes      | —                | Relation name, e.g. `"contains"`. |
| `target_types` | list of strings | yes      | —                | Type names this relation may target. |
| `direction`    | enum            | no       | `"many-to-many"` | Cardinality. Only `"many-to-many"` is valid today. |

`direction` is a closed enum; any value other than `many-to-many` errors at
load time. It exists now so that future cardinalities (e.g. one-to-many) can
be added without changing the surrounding shape.

### `[[ticket_types.fields]]`

A field schema entry describes one custom frontmatter field for the type.

| Key             | Type            | Required | Default | Meaning |
|-----------------|-----------------|----------|---------|---------|
| `name`          | string          | yes      | —       | Frontmatter key. |
| `type`          | enum            | yes      | —       | One of `string`, `boolean`, `integer`, `date`, `enum`, `list`. |
| `required`      | boolean         | no       | `false` | Whether the field must be present. |
| `description`   | string          | no       | —       | Human-readable description. |
| `allowed_values`| list of strings | no       | `[]`    | Permitted values, for `enum` fields. |
| `pattern`       | string (regex)  | no       | —       | Regex the value must match, for `string` fields. |

`type` is an **exhaustive, closed enum**. An unknown value such as `float`
fails to parse — there is no catch-all variant, so serde rejects it at load
time. This is intentional: a typo in a field type is a configuration error
that should surface immediately, not at some later validation step.

## Examples

### Minimal: a single type

```toml
[[ticket_types]]
name = "task"
prefix = "task"
```

### Hierarchy

```toml
[[ticket_types]]
name = "epic"
prefix = "epic"
allowed_children = ["task", "bug"]

[[ticket_types]]
name = "task"
prefix = "task"
# allowed_parents is derived from epic.allowed_children, but may be stated:
allowed_parents = ["epic"]

[[ticket_types]]
name = "bug"
prefix = "bug"
allowed_parents = ["epic"]
```

### Relations

```toml
[[ticket_types]]
name = "epic"
prefix = "epic"

  [[ticket_types.relations]]
  name = "contains"
  target_types = ["task", "bug"]
  direction = "many-to-many"   # optional; this is the default

[[ticket_types]]
name = "bug"
prefix = "bug"

  [[ticket_types.relations]]
  name = "blocks"
  target_types = ["task"]
```

### Field schemas

```toml
[[ticket_types]]
name = "bug"
prefix = "bug"

  [[ticket_types.fields]]
  name = "severity"
  type = "enum"
  required = true
  description = "Operational severity of the bug."
  allowed_values = ["sev1", "sev2", "sev3"]

  [[ticket_types.fields]]
  name = "reproducible"
  type = "boolean"

  [[ticket_types.fields]]
  name = "ticket_ref"
  type = "string"
  pattern = "^[A-Z]+-[0-9]+$"

  [[ticket_types.fields]]
  name = "found_on"
  type = "date"

  [[ticket_types.fields]]
  name = "tags"
  type = "list"
```

### Full example combining all shapes

```toml
[statuses]
list = ["todo", "in-progress", "done"]
default = "todo"

[[ticket_types]]
name = "epic"
prefix = "epic"
allowed_children = ["task", "bug"]

  [[ticket_types.relations]]
  name = "contains"
  target_types = ["task", "bug"]

  [[ticket_types.fields]]
  name = "objective"
  type = "string"
  required = true

[[ticket_types]]
name = "task"
prefix = "task"
allowed_parents = ["epic"]

  [[ticket_types.fields]]
  name = "estimate"
  type = "integer"
  description = "Estimated effort in points."

[[ticket_types]]
name = "bug"
prefix = "bug"
allowed_parents = ["epic"]

  [[ticket_types.fields]]
  name = "severity"
  type = "enum"
  required = true
  allowed_values = ["sev1", "sev2", "sev3"]
```

## Folding milestones into a `milestone` type (input for [task-94](../work/task-94.task.md)/95)

Today, milestones are a separate concept with their own prefix
(`ticket.milestone_prefix`, default `milestone`) and their own commands
(`ticketry milestone new`, `ticketry new --milestone <slug>`). A ticket joins
a milestone through its `milestones` frontmatter field, which holds milestone
UUID(s). This is effectively a hard-coded special-case of the more general
machinery defined above.

`[[ticket_types]]` lets us express milestones as just another type, which
removes the special case and unifies the model. The recommended migration:

```toml
[[ticket_types]]
name = "milestone"
prefix = "milestone"          # preserves existing milestone-* slugs
allowed_children = ["epic", "task", "bug"]

  [[ticket_types.relations]]
  name = "groups"
  target_types = ["epic", "task", "bug"]
  direction = "many-to-many"
```

Mapping from the current behavior:

- **Prefix.** `prefix = "milestone"` replaces the global
  `ticket.milestone_prefix`. Existing `milestone-N` slugs are unchanged, so
  no rename or reindex of historical tickets is required.
- **Membership.** The current `milestones` frontmatter field (a many-to-many
  list of milestone UUIDs) maps directly onto a `groups` relation (or,
  equivalently, onto `allowed_children` if membership is modeled as
  parent/child). A relation is the closer fit because a ticket can belong to
  multiple milestones, which is a many-to-many association rather than a
  single `parent_id`.
- **Commands.** `ticketry milestone new` becomes sugar for
  `ticketry new --type milestone`; `ticketry new --milestone <slug>` becomes
  sugar for attaching a `groups` relation. The legacy commands can remain as
  thin aliases for backward compatibility.

### Migration strategy (for [task-94](../work/task-94.task.md)/95)

1. **Opt-in first.** Treat the `milestone` type as optional. If a project does
   not declare it, milestones keep working through the existing
   `milestone_prefix` path. This keeps the change non-breaking.
2. **Derive, don't rewrite.** When a `milestone` type is declared, read
   existing `milestones` frontmatter as the `groups` relation. Do not rewrite
   ticket files; interpret the existing data through the new schema.
3. **Deprecate gradually.** Once the `milestone` type path is proven, the
   bespoke `milestone_prefix` config and milestone-specific code paths can be
   removed in a later task, with the legacy CLI verbs kept as aliases.

This keeps milestones fully working at every step while collapsing them into
the general type system — exactly the input [task-94](../work/task-94.task.md)/95 need to plan the
data-model and command-surface changes.
