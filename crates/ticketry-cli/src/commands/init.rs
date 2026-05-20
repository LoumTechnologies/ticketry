use anyhow::{bail, Result};
use std::fs;
use ticketry_core::Config;

pub fn run() -> Result<()> {
    let cwd = std::env::current_dir()?;
    let repo_root = match ticketry_core::git::find_repo_root(&cwd) {
        Ok(r) => r,
        Err(_) => bail!("Not inside a git repository. Run `git init` first."),
    };

    let work_dir = repo_root.join("work");
    let ticketry_dir = repo_root.join(".ticketry");

    // Create .ticketry/ (gitignored, never committed)
    fs::create_dir_all(&ticketry_dir)?;

    // Create work/ structure only if it doesn't already exist
    if work_dir.exists() {
        println!("work/ already exists — skipping scaffold");
    } else {
        let config_toml = r#"[statuses]
list = ["todo", "in-progress", "done", "blocked"]
default = "todo"

[ticket]
id_prefix = "task"
milestone_prefix = "milestone"
"#;
        fs::create_dir_all(&work_dir)?;
        fs::write(work_dir.join("config.toml"), config_toml)?;

        for status in &["todo", "in-progress", "done", "blocked"] {
            let dir = work_dir.join(status);
            fs::create_dir_all(&dir)?;
            fs::write(dir.join(".gitkeep"), "")?;
        }

        println!("Created work/ with default status directories.");
    }

    // Ensure .ticketry/ is gitignored
    let gitignore = repo_root.join(".gitignore");
    let entry = "/.ticketry/\n";
    if gitignore.exists() {
        let existing = fs::read_to_string(&gitignore)?;
        if !existing.contains(".ticketry") {
            let mut content = existing;
            if !content.ends_with('\n') {
                content.push('\n');
            }
            content.push_str(entry);
            fs::write(&gitignore, content)?;
            println!("Added .ticketry/ to .gitignore");
        }
    } else {
        fs::write(&gitignore, entry)?;
        println!("Created .gitignore with .ticketry/");
    }

    // Load config (guaranteed to exist at this point)
    let config = Config::load(&work_dir)?;

    // Write AGENTS.md
    let agents_path = repo_root.join("AGENTS.md");
    let agents_existed = agents_path.exists();
    fs::write(&agents_path, agents_md(&config))?;
    if agents_existed {
        println!("Updated AGENTS.md");
    } else {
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

    format!(
        r#"## Ticketry — ticket management

This repository uses **ticketry** for ticket tracking. Tickets are Markdown files
committed to git under `work/`. A local SQLite index (`.ticketry/index.db`,
never committed) enables fast queries across branches via the `ticketry` MCP server.

### MCP tools

Use these tools to manage tickets without touching the filesystem directly.

| Tool | Key parameters | Description |
|------|---------------|-------------|
| `list_tickets` | `status`, `assignee`, `milestone`, `label`, `all_branches` | List tickets with optional filters |
| `get_ticket` | `id` | Fetch full detail for one ticket |
| `create_ticket` | `title`, `status`, `parent`, `milestones[]` | Create a ticket (auto-assigns next ID) |
| `move_ticket` | `id`, `status` | Change a ticket's status (renames the file) |
| `delete_ticket` | `id` | Delete a ticket |
| `list_milestones` | — | List all milestones |
| `create_milestone` | `title`, `status` | Create a milestone |
| `sync` | — | Re-index all branches into the database |

### File layout

```
work/
  config.toml          ← defines valid statuses and ID prefixes
  <status>/
    {id_prefix}-N.md   ← top-level ticket
    {id_prefix}-N.M.md ← child ticket (sub-task of N)
    {ms_prefix}-N.md   ← milestone
```

Valid statuses: **{statuses}**
Default status for new tickets: **{default_status}**

### ID scheme

- `{id_prefix}-1` — top-level ticket
- `{id_prefix}-1.1` — first child of `{id_prefix}-1`
- `{id_prefix}-1.1.2` — second child of `{id_prefix}-1.1`
- `{ms_prefix}-1` — milestone

Parent is derived from the filename: the last `.N` segment is stripped.
`{id_prefix}-1.2` → parent `{id_prefix}-1`. Milestones cannot have children.

### Field ownership (hard rule)

Every field comes from **either** the file path **or** YAML frontmatter — never both.
Placing a path-derived field in frontmatter is a parse error.

| Source | Fields |
|--------|--------|
| File path | `id`, `status`, `parent_id`, `is_milestone` |
| YAML frontmatter | `title`, `assignee`, `labels`, `milestones`, `priority`, `created_at`, `updated_at` |
| Markdown body | `description` |

### Milestones

A ticket joins a milestone by listing the milestone's ID in its `milestones`
frontmatter array. One ticket can belong to multiple milestones simultaneously.
Milestones are just tickets with the `{ms_prefix}-` prefix; they have a status
and a description like any other ticket.

### Workflow examples

```
# Create a task and a child sub-task
create_ticket(title="Add login page", status="todo")
create_ticket(title="Write login form HTML", parent="{id_prefix}-1", status="todo")

# Move work forward
move_ticket(id="{id_prefix}-1.1", status="in-progress")
move_ticket(id="{id_prefix}-1.1", status="done")

# Group tasks under a milestone
create_milestone(title="v1.0 launch")
create_ticket(title="Deploy to prod", milestones=["{ms_prefix}-1"])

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
"#,
        statuses = statuses,
        default_status = default_status,
        id_prefix = id_prefix,
        ms_prefix = ms_prefix,
    )
}
