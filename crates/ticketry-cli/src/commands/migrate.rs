use anyhow::Result;
use chrono::Utc;
use std::collections::HashMap;
use ticketry_core::{parser, Config};
use uuid::Uuid;

/// Migrate tickets:
/// 1. Old format: `work/<status>/task-N.md` → flat `.task.md` layout (legacy).
/// 2. UUID+slug: convert sequential IDs to UUID v4, add slug labels, update references.
pub fn run() -> Result<()> {
    let cwd = std::env::current_dir()?;
    let repo_root = ticketry_core::git::find_repo_root(&cwd)?;
    let config = Config::load(&repo_root)?;
    let branch =
        ticketry_core::git::current_branch(&repo_root).unwrap_or_else(|_| "HEAD".to_string());

    // ── Phase 1: Old format migration (work/<status>/task-N.md) ──────────
    let (_, old_skipped) = migrate_old_format(&repo_root, &config)?;

    // ── Phase 2: UUID+slug migration ─────────────────────────────────────
    let (uuid_count, uuid_skipped, uuid_errors) = migrate_to_uuid_slug(&repo_root, &branch)?;

    // ── Phase 3: Clean up stale counter fields from .ticketry.toml ───────
    cleanup_config_counters(&repo_root)?;

    // ── Phase 4: Re-index ────────────────────────────────────────────────
    println!();
    println!(
        "UUID+slug: {uuid_count} migrated, {uuid_skipped} already done{}",
        if uuid_errors > 0 {
            format!(", {uuid_errors} errors")
        } else {
            String::new()
        }
    );
    if old_skipped > 0 {
        println!("Old format: {old_skipped} already in new layout.");
    }
    println!();
    println!("Re-indexing database…");
    let db = ticketry_core::Database::open(&repo_root.join(".ticketry").join("index.db"))?;
    db.reindex_branch(&repo_root, &branch)?;
    println!("Done. Run `ticketry index` to sync all branches.");
    Ok(())
}

// ── Phase 1: Old format ──────────────────────────────────────────────────────

fn migrate_old_format(repo_root: &std::path::Path, config: &Config) -> Result<(u32, u32)> {
    let work_dir = repo_root.join("work");
    if !work_dir.exists() {
        return Ok((0, 0));
    }

    let ms_prefix = format!("{}-", config.ticket.milestone_prefix);
    let mut migrated = 0u32;
    let mut skipped = 0u32;
    let mut errors = 0u32;

    for status in &config.statuses.list {
        let status_dir = work_dir.join(status);
        if !status_dir.is_dir() {
            continue;
        }
        let entries = match std::fs::read_dir(&status_dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            let path = entry.path();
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
            let stem = &name[..name.len() - 3];
            let is_milestone = stem.starts_with(&ms_prefix);
            let parent_id = if is_milestone {
                None
            } else {
                stem.rfind('.').map(|i| stem[..i].to_string())
            };
            let content = match std::fs::read_to_string(&path) {
                Ok(c) => c,
                Err(_) => {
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
                Err(_) => {
                    errors += 1;
                    continue;
                }
            };
            let new_ext = if is_milestone {
                ".milestone.md"
            } else {
                ".task.md"
            };
            let new_name = format!("{stem}{new_ext}");
            let new_path = path.parent().unwrap().join(&new_name);
            if std::fs::write(&new_path, &new_content).is_err()
                || std::fs::remove_file(&path).is_err()
            {
                errors += 1;
                continue;
            }
            println!("  {} → {}", name, new_name);
            migrated += 1;
        }
    }

    if migrated > 0 || skipped > 0 || errors > 0 {
        println!(
            "Old format: {} migrated, {} already done, {} errors",
            migrated, skipped, errors
        );
    }
    Ok((migrated, skipped))
}

/// Inject id, status, parent_id, is_milestone into the YAML frontmatter
/// for old-format files.
fn inject_identity_fields(
    content: &str,
    id: &str,
    status: &str,
    parent_id: Option<&str>,
    is_milestone: bool,
) -> anyhow::Result<String> {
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
    let mut map: serde_yaml::Value =
        serde_yaml::from_str(yaml_str).unwrap_or(serde_yaml::Value::Mapping(Default::default()));
    if let serde_yaml::Value::Mapping(ref mut m) = map {
        let key = |s: &str| serde_yaml::Value::String(s.to_string());
        let val = |s: &str| serde_yaml::Value::String(s.to_string());
        if !m.contains_key(key("id")) {
            m.insert(key("id"), val(id));
        }
        if !m.contains_key(key("status")) {
            m.insert(key("status"), val(status));
        }
        if let Some(pid) = parent_id {
            if !m.contains_key(key("parent_id")) {
                m.insert(key("parent_id"), val(pid));
            }
        }
        if is_milestone && !m.contains_key(key("is_milestone")) {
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

// ── Phase 2: UUID+slug migration ─────────────────────────────────────────────

/// Check if a string looks like a UUID v4 (contains hyphens in UUID pattern).
fn looks_like_uuid(s: &str) -> bool {
    s.len() >= 32 && s.chars().filter(|&c| c == '-').count() >= 4
}

/// Collect all old sequential IDs that need UUIDs.
fn collect_ids_needing_uuid(
    repo_root: &std::path::Path,
) -> Result<Vec<(std::path::PathBuf, String)>> {
    let paths = parser::scan_repo(repo_root)?;
    let mut result = Vec::new();
    for path in &paths {
        let content = std::fs::read_to_string(path)?;
        if let Ok((fm, _)) = parser::split_frontmatter(&content) {
            if !looks_like_uuid(&fm.id) {
                result.push((path.clone(), fm.id.clone()));
            }
        }
    }
    Ok(result)
}

/// Convert tickets to UUID+slug format.
/// Returns (migrated, skipped, errors).
fn migrate_to_uuid_slug(repo_root: &std::path::Path, branch: &str) -> Result<(u32, u32, u32)> {
    // ── Step 1: Build old_id → (new_uuid, slug) mapping ────────────────
    let needing = collect_ids_needing_uuid(repo_root)?;
    if needing.is_empty() {
        return Ok((0, 0, 0));
    }

    let mut id_map: HashMap<String, (String, String)> = HashMap::new();
    // old_id → (new_uuid, slug) where slug = old_id
    for (_, old_id) in &needing {
        let uuid = Uuid::new_v4().to_string();
        id_map.insert(old_id.clone(), (uuid, old_id.clone()));
    }

    let mut migrated = 0u32;
    let mut skipped = 0u32;
    let mut errors = 0u32;

    // ── Step 2: Rewrite all ticket files with UUID+slug ──────────────────
    let all_paths = parser::scan_repo(repo_root)?;
    for path in &all_paths {
        let content = match std::fs::read_to_string(path) {
            Ok(c) => c,
            Err(_) => {
                errors += 1;
                continue;
            }
        };

        let (mut fm, body) = match parser::split_frontmatter(&content) {
            Ok(f) => f,
            Err(_) => {
                errors += 1;
                continue;
            }
        };

        let mut changed = false;

        if let Some((new_uuid, slug)) = id_map.get(&fm.id) {
            // Update id to UUID.
            fm.id.clone_from(new_uuid);
            fm.slug.clone_from(slug);
            changed = true;
        }

        // Always ensure slug is present (even for files that already have UUIDs
        // but somehow missed slug from a partial prior migration).
        if fm.slug.is_empty() {
            fm.slug.clone_from(&fm.id);
            changed = true;
        }

        // Update parent_id reference if it points to an old sequential ID.
        if let Some(ref pid) = fm.parent_id {
            if let Some((new_uuid, _)) = id_map.get(pid.as_str()) {
                fm.parent_id = Some(new_uuid.clone());
                changed = true;
            }
        }

        // Update milestone references.
        let mut ms_changed = false;
        let new_milestones: Vec<String> = fm
            .milestones
            .iter()
            .map(|ms_id| {
                if let Some((new_uuid, _)) = id_map.get(ms_id.as_str()) {
                    ms_changed = true;
                    new_uuid.clone()
                } else {
                    ms_id.clone()
                }
            })
            .collect();
        if ms_changed {
            fm.milestones = new_milestones;
            changed = true;
        }

        // Update depends_on references.
        let mut dep_changed = false;
        let new_deps: Vec<String> = fm
            .depends_on
            .iter()
            .map(|dep_id| {
                if let Some((new_uuid, _)) = id_map.get(dep_id.as_str()) {
                    dep_changed = true;
                    new_uuid.clone()
                } else {
                    dep_id.clone()
                }
            })
            .collect();
        if dep_changed {
            fm.depends_on = new_deps;
            changed = true;
        }

        if !changed {
            skipped += 1;
            continue;
        }

        // Update timestamp.
        fm.updated_at = Utc::now();
        parser::canonicalize_frontmatter_for_write(&mut fm);

        // Serialize and write back.
        let yaml_str = serde_yaml::to_string(&fm)?;
        let new_content = if body.is_empty() {
            format!("---\n{yaml_str}---\n")
        } else {
            format!("---\n{yaml_str}---\n\n{body}")
        };

        if let Err(e) = std::fs::write(path, &new_content) {
            eprintln!("  Error writing {}: {e}", path.display());
            errors += 1;
            continue;
        }

        // Update the DB entry.
        if let Ok(db) = ticketry_core::Database::open(&repo_root.join(".ticketry").join("index.db"))
        {
            if let Ok(ticket) = parser::parse_ticket_file(path, branch) {
                let _ = db.upsert_ticket(&ticket);
            }
        }

        println!(
            "  {} → uuid:{} slug:{}",
            path.file_name().unwrap_or_default().to_string_lossy(),
            &fm.id,
            &fm.slug
        );
        migrated += 1;
    }

    Ok((migrated, skipped, errors))
}

// ── Migrate command (no args needed) — config counters are inferred ──────────

fn cleanup_config_counters(repo_root: &std::path::Path) -> Result<()> {
    let config_path = repo_root.join(".ticketry.toml");
    let content = std::fs::read_to_string(&config_path)?;

    // Remove id_counter and milestone_counter lines — they're no-ops now
    // since the Config struct no longer deserializes them.
    let cleaned: String = content
        .lines()
        .filter(|line| {
            let trimmed = line.trim();
            !trimmed.starts_with("id_counter") && !trimmed.starts_with("milestone_counter")
        })
        .collect::<Vec<_>>()
        .join("\n");

    if cleaned != content {
        std::fs::write(&config_path, cleaned + "\n")?;
        println!("  Cleaned up stale counter fields from .ticketry.toml");
    }
    Ok(())
}

// ── Migrate command (no args needed) — config counters are inferred ──────────
