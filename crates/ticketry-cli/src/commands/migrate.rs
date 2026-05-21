use anyhow::Result;
use ticketry_core::{parser, Config};

/// Migrate tickets from the old `work/<status>/task-N.md` layout to the new format:
/// - Inject `id`, `status`, `parent_id`, `is_milestone` into YAML frontmatter.
/// - Rename `task-N.md` → `task-N.task.md` and `milestone-N.md` → `milestone-N.milestone.md`.
pub fn run() -> Result<()> {
    let cwd = std::env::current_dir()?;
    let repo_root = ticketry_core::git::find_repo_root(&cwd)?;
    let config = Config::load(&repo_root)?;
    let work_dir = repo_root.join("work");

    if !work_dir.exists() {
        println!("No work/ directory found — nothing to migrate.");
        return Ok(());
    }

    let ms_prefix = format!("{}-", config.ticket.milestone_prefix);
    let mut migrated = 0;
    let mut skipped = 0;
    let mut errors = 0;

    for status in &config.statuses.list {
        let status_dir = work_dir.join(status);
        if !status_dir.is_dir() {
            continue;
        }

        let entries = match std::fs::read_dir(&status_dir) {
            Ok(e) => e,
            Err(e) => {
                eprintln!("Cannot read {}: {e}", status_dir.display());
                continue;
            }
        };

        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            let path = entry.path();

            // Only process plain `.md` files — skip already-migrated ones.
            let name = match path.file_name().and_then(|n| n.to_str()) {
                Some(n) => n.to_string(),
                None => continue,
            };

            if name.ends_with(".task.md") || name.ends_with(".milestone.md") {
                skipped += 1;
                continue;
            }
            if !name.ends_with(".md") {
                continue;
            }

            let stem = &name[..name.len() - 3]; // strip ".md"
            let is_milestone = stem.starts_with(&ms_prefix);

            // Derive parent_id from the stem (e.g. "task-1.2" → "task-1").
            let parent_id = if is_milestone {
                None
            } else {
                stem.rfind('.').map(|i| stem[..i].to_string())
            };

            // Read current content and inject missing frontmatter fields.
            let content = match std::fs::read_to_string(&path) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("Cannot read {}: {e}", path.display());
                    errors += 1;
                    continue;
                }
            };

            let new_content = match inject_identity_fields(
                &content,
                stem,
                status,
                parent_id.as_deref(),
                is_milestone,
            ) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("Cannot migrate {}: {e}", path.display());
                    errors += 1;
                    continue;
                }
            };

            // Rename: task-N.md → task-N.task.md (or .milestone.md).
            let new_ext = if is_milestone { ".milestone.md" } else { ".task.md" };
            let new_name = format!("{stem}{new_ext}");
            let new_path = path.parent().unwrap().join(&new_name);

            if let Err(e) = std::fs::write(&new_path, &new_content) {
                eprintln!("Cannot write {}: {e}", new_path.display());
                errors += 1;
                continue;
            }

            if let Err(e) = std::fs::remove_file(&path) {
                eprintln!("Cannot remove old file {}: {e}", path.display());
                errors += 1;
                // Don't count as success since we left a duplicate.
                continue;
            }

            println!("  {} → {}", name, new_name);
            migrated += 1;
        }
    }

    // Update id_counter and milestone_counter to reflect existing IDs.
    let _ = update_counters(&repo_root, &mut Config::load(&repo_root)?);

    println!(
        "\nMigrated {migrated} ticket(s){}{}",
        if skipped > 0 { format!(", {skipped} already migrated") } else { String::new() },
        if errors > 0 { format!(", {errors} error(s)") } else { String::new() },
    );
    println!("Run `ticketry index` to rebuild the database.");
    Ok(())
}

/// Parse the old-format content and add `id`, `status`, `parent_id`, `is_milestone`
/// to the YAML frontmatter if they aren't already present.
fn inject_identity_fields(
    content: &str,
    id: &str,
    status: &str,
    parent_id: Option<&str>,
    is_milestone: bool,
) -> anyhow::Result<String> {
    // Extract the frontmatter block.
    let trimmed = content.trim_start_matches('\n');
    if !trimmed.starts_with("---\n") {
        anyhow::bail!("no YAML frontmatter found");
    }
    let rest = &trimmed[4..];
    let (yaml_end, body_start) = if let Some(pos) = rest.find("\n---\n") {
        (pos, pos + 5)
    } else if rest.ends_with("\n---") {
        (rest.len() - 4, rest.len())
    } else {
        anyhow::bail!("unclosed frontmatter block");
    };

    let yaml_str = &rest[..yaml_end];
    let body = &rest[body_start..];

    let mut map: serde_yaml::Value = serde_yaml::from_str(yaml_str)
        .unwrap_or(serde_yaml::Value::Mapping(Default::default()));

    if let serde_yaml::Value::Mapping(ref mut m) = map {
        let key = |s: &str| serde_yaml::Value::String(s.to_string());
        let val = |s: &str| serde_yaml::Value::String(s.to_string());

        if !m.contains_key(&key("id")) {
            m.insert(key("id"), val(id));
        }
        if !m.contains_key(&key("status")) {
            m.insert(key("status"), val(status));
        }
        if let Some(pid) = parent_id {
            if !m.contains_key(&key("parent_id")) {
                m.insert(key("parent_id"), val(pid));
            }
        }
        if is_milestone && !m.contains_key(&key("is_milestone")) {
            m.insert(key("is_milestone"), serde_yaml::Value::Bool(true));
        }
    }

    let new_yaml = serde_yaml::to_string(&map)?;
    let body_trimmed = body.trim_start_matches('\n');
    if body_trimmed.is_empty() {
        Ok(format!("---\n{new_yaml}---\n"))
    } else {
        Ok(format!("---\n{new_yaml}---\n\n{body_trimmed}"))
    }
}

/// Scan migrated files to find the max task/milestone counter and update .ticketry.toml.
fn update_counters(repo_root: &std::path::Path, config: &mut Config) -> anyhow::Result<()> {
    let paths = parser::scan_repo(repo_root)?;
    let task_prefix = format!("{}-", config.ticket.id_prefix);
    let ms_prefix = format!("{}-", config.ticket.milestone_prefix);

    let mut max_task: u64 = config.ticket.id_counter;
    let mut max_ms: u64 = config.ticket.milestone_counter;

    for path in &paths {
        if let Ok(ticket) = parser::parse_ticket_file(path, "HEAD") {
            if ticket.is_milestone {
                if let Some(n) = ticket.id.strip_prefix(&ms_prefix) {
                    if let Ok(n) = n.parse::<u64>() {
                        max_ms = max_ms.max(n);
                    }
                }
            } else if ticket.parent_id.is_none() {
                if let Some(n) = ticket.id.strip_prefix(&task_prefix) {
                    if !n.contains('.') {
                        if let Ok(n) = n.parse::<u64>() {
                            max_task = max_task.max(n);
                        }
                    }
                }
            }
        }
    }

    config.ticket.id_counter = max_task;
    config.ticket.milestone_counter = max_ms;
    config.save(repo_root)?;
    Ok(())
}
