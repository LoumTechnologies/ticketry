use anyhow::{Context, Result};
use clap::Args;
use std::path::{Path, PathBuf};

#[derive(Args)]
pub struct McpSetupArgs {
    /// Agents to configure: claude-code, cursor, windsurf, zed, codex.
    /// If omitted, claude-code is always configured plus any others whose
    /// config directories are already present on this machine.
    #[arg(long, value_name = "AGENT")]
    agent: Vec<String>,

    /// For claude-code: write to ~/.claude/settings.json (user-global) instead
    /// of .claude/settings.json (project-local).
    #[arg(long)]
    global: bool,

    /// Print what would be written without making any changes.
    #[arg(long)]
    dry_run: bool,
}

pub fn run(args: McpSetupArgs) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let repo_root = ticketry_core::git::find_repo_root(&cwd)?;
    let mcp_bin = find_mcp_binary();

    let agents: Vec<&str> = if args.agent.is_empty() {
        auto_detect_agents(&repo_root, args.global)
    } else {
        args.agent.iter().map(|s| s.as_str()).collect()
    };

    if agents.is_empty() {
        println!("No agents detected. Use --agent to specify one explicitly.");
        return Ok(());
    }

    for agent in &agents {
        match *agent {
            "claude-code" => {
                configure_claude_code(&repo_root, &mcp_bin, args.global, args.dry_run)?;
            }
            "cursor" => {
                configure_cursor(&repo_root, &mcp_bin, args.dry_run)?;
            }
            "windsurf" => {
                configure_windsurf(&mcp_bin, args.dry_run)?;
            }
            "zed" => {
                configure_zed(&mcp_bin, args.dry_run)?;
            }
            "codex" => {
                configure_codex(&mcp_bin, args.dry_run)?;
            }
            other => {
                eprintln!(
                    "Unknown agent '{other}'. Supported: claude-code, cursor, windsurf, zed, codex"
                );
            }
        }
    }

    Ok(())
}

// ── Agent detection ──────────────────────────────────────────────────────────

fn auto_detect_agents<'a>(repo_root: &Path, global: bool) -> Vec<&'a str> {
    let home = home_dir();
    let mut agents = Vec::new();

    // claude-code: always included
    let _ = (repo_root, global); // used by configure_claude_code, not detection
    agents.push("claude-code");

    // cursor: .cursor/ in repo root or ~/.cursor/ exists
    if repo_root.join(".cursor").exists()
        || home.as_ref().is_some_and(|h| h.join(".cursor").exists())
    {
        agents.push("cursor");
    }

    // windsurf: ~/.codeium/windsurf/ exists
    if home
        .as_ref()
        .is_some_and(|h| h.join(".codeium").join("windsurf").exists())
    {
        agents.push("windsurf");
    }

    // zed: ~/.config/zed/ exists
    if home
        .as_ref()
        .is_some_and(|h| h.join(".config").join("zed").exists())
    {
        agents.push("zed");
    }

    // codex: ~/.codex/ exists
    if home.as_ref().is_some_and(|h| h.join(".codex").exists()) {
        agents.push("codex");
    }

    agents
}

// ── Binary path ──────────────────────────────────────────────────────────────

fn find_mcp_binary() -> String {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("ticketry-mcp");
            if candidate.exists() {
                return candidate.to_string_lossy().into_owned();
            }
        }
    }
    "ticketry-mcp".to_string()
}

// ── Per-agent configurators ──────────────────────────────────────────────────

fn configure_claude_code(
    repo_root: &Path,
    mcp_bin: &str,
    global: bool,
    dry_run: bool,
) -> Result<()> {
    let settings_path = if global {
        home_dir()
            .context("Cannot determine home directory")?
            .join(".claude")
            .join("settings.json")
    } else {
        repo_root.join(".claude").join("settings.json")
    };

    let server_entry = serde_json::json!({
        "command": mcp_bin,
        "args": []
    });

    upsert_json_mcp_servers(
        &settings_path,
        "ticketry",
        server_entry,
        dry_run,
        "claude-code",
    )
}

fn configure_cursor(repo_root: &Path, mcp_bin: &str, dry_run: bool) -> Result<()> {
    let settings_path = repo_root.join(".cursor").join("mcp.json");

    let server_entry = serde_json::json!({
        "command": mcp_bin,
        "args": []
    });

    upsert_json_mcp_servers(&settings_path, "ticketry", server_entry, dry_run, "cursor")
}

fn configure_windsurf(mcp_bin: &str, dry_run: bool) -> Result<()> {
    let settings_path = home_dir()
        .context("Cannot determine home directory")?
        .join(".codeium")
        .join("windsurf")
        .join("mcp_config.json");

    let server_entry = serde_json::json!({
        "command": mcp_bin,
        "args": []
    });

    upsert_json_mcp_servers(
        &settings_path,
        "ticketry",
        server_entry,
        dry_run,
        "windsurf",
    )
}

fn configure_zed(mcp_bin: &str, dry_run: bool) -> Result<()> {
    // Zed uses "context_servers" with a different schema.
    let settings_path = home_dir()
        .context("Cannot determine home directory")?
        .join(".config")
        .join("zed")
        .join("settings.json");

    let server_entry = serde_json::json!({
        "command": {
            "path": mcp_bin,
            "args": []
        }
    });

    upsert_json_context_servers(&settings_path, "ticketry-mcp", server_entry, dry_run)
}

fn configure_codex(mcp_bin: &str, dry_run: bool) -> Result<()> {
    // OpenAI Codex CLI uses ~/.codex/config.yaml with an mcpServers map.
    let config_path = home_dir()
        .context("Cannot determine home directory")?
        .join(".codex")
        .join("config.yaml");

    upsert_yaml_mcp_servers(&config_path, "ticketry", mcp_bin, dry_run)
}

// ── JSON helpers ─────────────────────────────────────────────────────────────

/// Merge `{ "mcpServers": { server_name: entry } }` into a JSON settings file.
fn upsert_json_mcp_servers(
    path: &Path,
    server_name: &str,
    entry: serde_json::Value,
    dry_run: bool,
    agent_label: &str,
) -> Result<()> {
    let mut root = read_json_object(path)?;

    let mcp_servers = root
        .entry("mcpServers")
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));

    if let serde_json::Value::Object(ref mut servers) = mcp_servers {
        servers.insert(server_name.to_string(), entry);
    }

    let json = serde_json::to_string_pretty(&root)?;
    write_or_print(path, &json, dry_run, agent_label)
}

/// Merge `{ "context_servers": { server_name: entry } }` into a JSON settings file.
fn upsert_json_context_servers(
    path: &Path,
    server_name: &str,
    entry: serde_json::Value,
    dry_run: bool,
) -> Result<()> {
    let mut root = read_json_object(path)?;

    let context_servers = root
        .entry("context_servers")
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));

    if let serde_json::Value::Object(ref mut servers) = context_servers {
        servers.insert(server_name.to_string(), entry);
    }

    let json = serde_json::to_string_pretty(&root)?;
    write_or_print(path, &json, dry_run, "zed")
}

fn read_json_object(path: &Path) -> Result<serde_json::Map<String, serde_json::Value>> {
    if !path.exists() {
        return Ok(serde_json::Map::new());
    }
    let content =
        std::fs::read_to_string(path).with_context(|| format!("Reading {}", path.display()))?;
    let value: serde_json::Value = serde_json::from_str(&content)
        .with_context(|| format!("Parsing JSON from {}", path.display()))?;
    match value {
        serde_json::Value::Object(m) => Ok(m),
        _ => Ok(serde_json::Map::new()),
    }
}

// ── YAML helper ──────────────────────────────────────────────────────────────

fn upsert_yaml_mcp_servers(
    path: &Path,
    server_name: &str,
    mcp_bin: &str,
    dry_run: bool,
) -> Result<()> {
    let mut root: serde_yaml::Value = if path.exists() {
        let content =
            std::fs::read_to_string(path).with_context(|| format!("Reading {}", path.display()))?;
        serde_yaml::from_str(&content)
            .with_context(|| format!("Parsing YAML from {}", path.display()))?
    } else {
        serde_yaml::Value::Mapping(serde_yaml::Mapping::new())
    };

    if let serde_yaml::Value::Mapping(ref mut map) = root {
        let mcp_key = serde_yaml::Value::String("mcpServers".to_string());
        let servers = map
            .entry(mcp_key)
            .or_insert_with(|| serde_yaml::Value::Mapping(serde_yaml::Mapping::new()));

        if let serde_yaml::Value::Mapping(ref mut servers_map) = servers {
            let entry_key = serde_yaml::Value::String(server_name.to_string());
            let mut entry = serde_yaml::Mapping::new();
            entry.insert(
                serde_yaml::Value::String("command".to_string()),
                serde_yaml::Value::String(mcp_bin.to_string()),
            );
            entry.insert(
                serde_yaml::Value::String("args".to_string()),
                serde_yaml::Value::Sequence(vec![]),
            );
            servers_map.insert(entry_key, serde_yaml::Value::Mapping(entry));
        }
    }

    let yaml = serde_yaml::to_string(&root)?;
    write_or_print(path, &yaml, dry_run, "codex")
}

// ── I/O helper ───────────────────────────────────────────────────────────────

fn write_or_print(path: &Path, content: &str, dry_run: bool, agent_label: &str) -> Result<()> {
    if dry_run {
        println!("--- {agent_label}: {} ---", path.display());
        println!("{content}");
        return Ok(());
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Creating directory {}", parent.display()))?;
    }
    std::fs::write(path, content).with_context(|| format!("Writing {}", path.display()))?;
    println!("Configured {agent_label}: {}", path.display());
    Ok(())
}

// ── Platform home dir ────────────────────────────────────────────────────────

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
}
