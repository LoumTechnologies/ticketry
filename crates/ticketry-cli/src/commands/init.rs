use anyhow::{bail, Result};
use std::fs;
use ticketry_core::Config;

pub fn run() -> Result<()> {
    let cwd = std::env::current_dir()?;
    let repo_root = match ticketry_core::git::find_repo_root(&cwd) {
        Ok(r) => r,
        Err(_) => bail!("Not inside a git repository. Run `git init` first."),
    };

    let ticketry_dir = repo_root.join(".ticketry");

    // Create .ticketry/ (gitignored, never committed)
    fs::create_dir_all(&ticketry_dir)?;

    // Create .ticketry.toml only if it doesn't already exist
    let config_path = repo_root.join(".ticketry.toml");
    if config_path.exists() {
        println!(".ticketry.toml already exists — skipping scaffold");
    } else {
        let config_toml = r#"[statuses]
list = ["todo", "in-progress", "done", "blocked"]
default = "todo"

[ticket]
id_prefix = "task"
milestone_prefix = "milestone"
default_location = "work"
"#;
        fs::write(&config_path, config_toml)?;

        // Create the default work directory
        let work_dir = repo_root.join("work");
        fs::create_dir_all(&work_dir)?;
        fs::write(work_dir.join(".gitkeep"), "")?;

        println!("Created .ticketry.toml and work/ directory.");
    }

    // Ensure .ticketry/ (and its index.db) is gitignored.
    ensure_gitignore(&repo_root)?;
    // If .ticketry/ was accidentally committed before, untrack it now.
    let _ = std::process::Command::new("git")
        .args(["rm", "--cached", "-r", "-q", ".ticketry/"])
        .current_dir(&repo_root)
        .status();

    // Load config (guaranteed to exist at this point)
    let config = Config::load(&repo_root)?;

    // Write AGENTS.md — append/update the ticketry section, never overwrite other content
    let agents_path = repo_root.join("AGENTS.md");
    let section = agents_md(&config);
    const SECTION_HEADING: &str = "## Ticketry — ticket management";
    const SECTION_END: &str = "[//]: # (END TICKETRY DESCRIPTION)";
    if agents_path.exists() {
        let existing = fs::read_to_string(&agents_path)?;
        if let Some(start) = existing.find(SECTION_HEADING) {
            // Replace the existing ticketry section up to the end sentinel (inclusive)
            let after_start = start + SECTION_HEADING.len();
            let end = existing[after_start..]
                .find(SECTION_END)
                .map(|i| after_start + i + SECTION_END.len())
                .unwrap_or(existing.len());
            let mut content = existing[..start].to_string();
            content.push_str(&section);
            content.push_str(&existing[end..]);
            fs::write(&agents_path, content)?;
        } else {
            let mut content = existing;
            if !content.ends_with('\n') {
                content.push('\n');
            }
            content.push('\n');
            content.push_str(&section);
            fs::write(&agents_path, content)?;
        }
        println!("Updated AGENTS.md");
    } else {
        fs::write(&agents_path, &section)?;
        println!("Created AGENTS.md");
    }

    // Write CLAUDE.md: create with @include if absent, otherwise add include line
    let claude_path = repo_root.join("CLAUDE.md");
    if claude_path.exists() {
        let existing = fs::read_to_string(&claude_path)?;
        if !existing.contains("@AGENTS.md") {
            let mut content = existing;
            if !content.ends_with('\n') {
                content.push('\n');
            }
            content.push_str("\n@AGENTS.md\n");
            fs::write(&claude_path, content)?;
            println!("Added @AGENTS.md include to existing CLAUDE.md");
        } else {
            println!("CLAUDE.md already includes AGENTS.md — skipping");
        }
    } else {
        fs::write(&claude_path, "@AGENTS.md\n")?;
        println!("Created CLAUDE.md");
    }

    println!("ticketry initialized. Run `ticketry index` to build the database.");
    Ok(())
}

fn agents_md(config: &Config) -> String {
    let statuses = config.statuses.list.join(", ");
    let default_status = &config.statuses.default;
    let id_prefix = &config.ticket.id_prefix;
    let ms_prefix = &config.ticket.milestone_prefix;
    let default_location = &config.ticket.default_location;

    format!(
        r#"## Ticketry — ticket management

This repository uses **ticketry** for ticket tracking. Tickets are Markdown files
committed to git anywhere in the repo (default: `{default_location}/`). A local SQLite
index (`.ticketry/index.db`, never committed) enables fast queries across branches
via the `ticketry` MCP server.

### MCP tools

Use these tools to manage tickets without touching the filesystem directly.

| Tool | Key parameters | Description |
|------|---------------|-------------|
| `list_tickets` | `status`, `assignee`, `milestone`, `label`, `all_branches` | List tickets with optional filters |
| `get_ticket` | `id` | Fetch full detail for one ticket |
| `create_ticket` | `title`, `status`, `parent`, `milestones[]`, `path` | Create a ticket (auto-assigns next ID) |
| `move_ticket` | `id`, `status` | Change a ticket's status (edits frontmatter in-place) |
| `delete_ticket` | `id` | Delete a ticket |
| `list_milestones` | — | List all milestones |
| `create_milestone` | `title`, `status` | Create a milestone |
| `sync` | — | Re-index all branches into the database |

### File format

Tickets use the `.task.md` extension, milestones use `.milestone.md`.
All fields — including `id`, `status`, and `parent_id` — live in YAML frontmatter.
Files can be placed anywhere in the repo; the indexer scans the whole tree.

```
{default_location}/
  {id_prefix}-1.task.md   ← top-level ticket
  {id_prefix}-1.1.task.md ← child ticket (sub-task of task-1)
  {ms_prefix}-1.milestone.md ← milestone
```

Valid statuses: **{statuses}**
Default status for new tickets: **{default_status}**

### Frontmatter fields

| Field | Description |
|-------|-------------|
| `id` | Unique ticket ID (e.g. `{id_prefix}-1`) |
| `status` | Current status (one of: {statuses}) |
| `parent_id` | Parent ticket ID for sub-tasks |
| `is_milestone` | `true` for milestone files |
| `title` | Short title |
| `assignee`, `labels`, `milestones`, `depends_on`, `priority` | Optional metadata |
| `created_at`, `updated_at` | ISO-8601 timestamps |

### ID scheme

- `{id_prefix}-1` — top-level ticket
- `{id_prefix}-1.1` — first child of `{id_prefix}-1`
- `{id_prefix}-1.1.2` — second child of `{id_prefix}-1.1`
- `{ms_prefix}-1` — milestone

### Milestones

A ticket joins a milestone by listing the milestone's ID in its `milestones`
frontmatter array. One ticket can belong to multiple milestones simultaneously.

### Dependency tracking

The `depends_on` frontmatter field lists tickets that must be `done` before this
ticket is unblocked. References can use either **slugs** or **UUIDs**:

```yaml
depends_on:
  - "task-2"           # slug — resolved to UUID automatically on reindex
  - "a1b2c3d4-..."     # UUID — canonical, conflict-free
```

**Auto-normalization**: during `ticketry index`, any slug-based `depends_on`
entries that resolve to a **unique** ticket are automatically rewritten to UUIDs
in the YAML frontmatter. If a slug is ambiguous (multiple tickets share it), the
slug is preserved and the dependency is resolved at query time.

Query unblocked work:

```sh
ticketry next                                    # tickets with no pending dependencies
ticketry blocked                                 # tickets waiting on something else
ticketry next --milestone milestone-1        # unblocked within a milestone
```

### Workflow examples

```
# Create a task and a child sub-task
create_ticket(title="Add login page", status="todo")
create_ticket(title="Write login form HTML", parent="{id_prefix}-1", status="todo")

# Move work forward (edits frontmatter in-place — file never moves)
move_ticket(id="{id_prefix}-1.1", status="in-progress")
move_ticket(id="{id_prefix}-1.1", status="done")

# Group tasks under a milestone
create_milestone(title="v1.0 launch")
create_ticket(title="Deploy to prod", milestones=["{ms_prefix}-1"])

# Place ticket in a non-default directory
create_ticket(title="Ops runbook", path="ops/runbooks/deploy-checklist.task.md")

# Query
list_tickets(status="in-progress")
list_tickets(milestone="{ms_prefix}-1")
list_tickets(all_branches=true)
```

### Keeping the index fresh

The index updates automatically when you use the CLI or MCP tools. If you move
or edit files by hand, run:

```sh
ticketry index   # current branch only
ticketry sync    # all local branches
```

### Migrating from the old format

If this repo previously used the old `work/<status>/task-N.md` layout, run:

```sh
ticketry migrate
```

This injects `id`, `status`, and `parent_id` into frontmatter and renames files
to `.task.md` / `.milestone.md` in-place.

[//]: # (END TICKETRY DESCRIPTION)
"#,
        statuses = statuses,
        default_status = default_status,
        id_prefix = id_prefix,
        ms_prefix = ms_prefix,
        default_location = default_location,
    )
}

fn ensure_gitignore(repo_root: &std::path::Path) -> Result<()> {
    let gitignore = repo_root.join(".gitignore");
    // Use the directory pattern — covers index.db and everything else under .ticketry/.
    let entry = "/.ticketry/\n";

    if gitignore.exists() {
        let existing = fs::read_to_string(&gitignore)?;
        // Match the exact line rather than a substring to avoid false positives
        // (e.g. a comment mentioning ".ticketry").
        if existing.lines().any(|l| l.trim() == "/.ticketry/" || l.trim() == ".ticketry/") {
            println!(".ticketry/ already gitignored — skipping");
            return Ok(());
        }
        let mut content = existing;
        if !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(entry);
        fs::write(&gitignore, content)?;
        println!("Added .ticketry/ to .gitignore");
    } else {
        fs::write(&gitignore, entry)?;
        println!("Created .gitignore with .ticketry/");
    }
    Ok(())
}
