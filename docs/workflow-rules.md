# Workflow Rules

Workflow rules are **declarative transition guards**. They live in
`.ticketry.toml` under the `[workflow]` table and block a status (or field)
change when their conditions are not met. New rules are added by editing TOML —
no Rust changes are required for any of the shapes described here.

```toml
[workflow]

[[workflow.rules]]
code = "reviewer-required"
on_transition_to = "in-progress"
message = "Pick a reviewer from the allowlist first."
require = { field = "reviewer", one_of = ["alice", "bob"] }
```

## Rule fields

Each `[[workflow.rules]]` entry is a table with the following keys. Unknown keys
are a **load error** (`deny_unknown_fields`), so a typo fails loudly rather than
being silently ignored.

| Field | Required | Type | Meaning |
|---|---|---|---|
| `code` | yes | string | Machine-readable identifier. Surfaced in health-check output and AGENTS.md. |
| `on_transition_to` | yes | string | The rule only fires when a ticket transitions *into* this status. |
| `require` | one-of | condition | Block the transition **unless** this single condition holds. |
| `require_all` | one-of | array of conditions | Block the transition **unless all** of these conditions hold (AND). |
| `forbid_if` | one-of | condition | Block the transition **if** this condition holds (negative guard). |
| `message` | yes | string | User-facing explanation shown when the rule blocks a transition. |
| `severity` | no | `"error"` \| `"warn"` | `error` (default) blocks the transition; `warn` allows it but surfaces a warning. |

### Mutual exclusivity

Exactly **one** of `require`, `require_all`, or `forbid_if` must be set per rule.
Setting zero or more than one is a **load error**, reported with the offending
rule's `code`. Pick the shape that matches your intent:

- positive single condition → `require`
- positive multiple conditions (AND) → `require_all`
- negative condition → `forbid_if`

## Condition vocabulary

A **condition** inspects a single ticket field. The vocabulary is shared with
automations (see [task-84](../work/task-84.task.md)), so the same matchers are reused across both
features. Each condition sets `field` plus exactly one matcher:

| Matcher | Example | Holds when |
|---|---|---|
| `present` | `{ field = "reviewer", present = true }` | the field is non-null / non-empty |
| `eq` | `{ field = "tested", eq = true }` | the field equals the value exactly |
| `one_of` | `{ field = "reviewer", one_of = ["alice", "bob"] }` | the field value is in the set |
| `becomes` | `{ field = "status", becomes = "done" }` | the field *changed to* this value (automation triggers only) |

`becomes` is part of the shared vocabulary but is only meaningful for automation
triggers; workflow-rule evaluation ignores it. It is documented here because
the `Condition` type is owned by the workflow-rules module.

Values for `eq`, `one_of`, and `becomes` are ordinary TOML values — strings,
booleans, integers, etc. — so `eq = true` and `eq = "alice"` both work.

## The three rule shapes

### 1. Transition guard

Block entering a status unless a single field condition holds.

```toml
[[workflow.rules]]
code = "reviewer-required"
on_transition_to = "in-progress"
message = "Pick a reviewer from the allowlist first."
require = { field = "reviewer", one_of = ["alice", "bob"] }
```

### 2. Field precondition (AND)

Require several fields simultaneously before a transition is allowed.

```toml
[[workflow.rules]]
code = "tested-before-merge"
on_transition_to = "done"
message = "Mark the ticket tested and assign a reviewer before merging."
require_all = [
    { field = "tested",   eq = true },
    { field = "reviewer", present = true },
]
```

### 3. Permanent state guard

Block a transition if a historical field is set — a one-way door.

```toml
[[workflow.rules]]
code = "no-cancel-after-merge"
on_transition_to = "cancelled"
message = "Merged work cannot be cancelled."
forbid_if = { field = "merged_at", present = true }
```

## Worked use cases

The three named use cases map directly onto the three shapes above:

### Reviewer allowlist

Only let work start once a reviewer from a known set is assigned.

```toml
[[workflow.rules]]
code = "reviewer-allowlist"
on_transition_to = "in-progress"
message = "Assign a reviewer from the allowlist (alice, bob, carol)."
require = { field = "reviewer", one_of = ["alice", "bob", "carol"] }
```

### Tested before merge

Don't allow a ticket to reach `done` until it is both tested and reviewed.

```toml
[[workflow.rules]]
code = "tested-before-merge"
on_transition_to = "done"
message = "A ticket must be tested and reviewed before it can be marked done."
require_all = [
    { field = "tested",   eq = true },
    { field = "reviewer", present = true },
]
```

### No cancel after merge

Once merged, a ticket can never be cancelled.

```toml
[[workflow.rules]]
code = "no-cancel-after-merge"
on_transition_to = "cancelled"
message = "Merged work cannot be cancelled."
forbid_if = { field = "merged_at", present = true }
```

## Schema notes for implementers

- Rules deserialize into `ticketry_core::config::WorkflowRule`; conditions into
  the shared `ticketry_core::config::Condition`.
- The `[workflow]` table deserializes into `WorkflowConfig`, which is
  `#[serde(default)]`, so configs without a `[workflow]` table — or without any
  rules — load fine.
- Mutual exclusivity is enforced at load time, not by serde; an invalid rule
  fails `Config::load` with a `Config` error naming the rule's `code`.
