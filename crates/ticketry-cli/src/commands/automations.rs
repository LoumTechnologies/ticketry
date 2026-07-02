use std::path::Path;

use ticketry_core::{
    workflow::{
        event_from_proposed_change, format_action_display, run_automations_after_mutation,
        ticket_to_fields, AutomationEffect, AutomationEvent, ProposedChange,
    },
    Config, Database, Ticket,
};

/// Fire configured workflow automations after a successful status mutation and
/// print one indented summary line per applied effect.
pub fn fire_after_status_change(
    ticket_id: &str,
    config: &Config,
    db: &Database,
    branch: &str,
    repo_root: &Path,
) {
    let Ok(ticket) = db.get_ticket(ticket_id, branch) else {
        return;
    };

    let event = AutomationEvent::StatusBecame {
        new_status: ticket.status.clone(),
    };
    fire_after_mutation(ticket_id, &event, config, db, branch, repo_root);
}

/// Fire automations for each proposed change after a successful mutation.
pub fn fire_after_changes(
    ticket_id: &str,
    before: &Ticket,
    changes: &[ProposedChange],
    config: &Config,
    db: &Database,
    branch: &str,
    repo_root: &Path,
) {
    if changes.is_empty() {
        return;
    }

    let before_fields = ticket_to_fields(before);
    for change in changes {
        let Some(event) = event_from_proposed_change(change, &before_fields) else {
            continue;
        };
        fire_after_mutation(ticket_id, &event, config, db, branch, repo_root);
    }
}

fn fire_after_mutation(
    ticket_id: &str,
    event: &AutomationEvent,
    config: &Config,
    db: &Database,
    branch: &str,
    repo_root: &Path,
) {
    if config.workflow.automations.is_empty() {
        return;
    }

    let Ok(ticket) = db.get_ticket(ticket_id, branch) else {
        return;
    };
    let fields = ticket_to_fields(&ticket);

    match run_automations_after_mutation(
        ticket_id,
        &fields,
        event,
        &config.workflow.automations,
        db,
        branch,
        config,
    ) {
        Ok(applied) => {
            print_applied_automations(&applied, db, branch);
            restage_applied_targets(repo_root, &applied, db, branch);
        }
        Err(e) => eprintln!("Warning: automations failed: {e}"),
    }
}

fn print_applied_automations(applied: &[AutomationEffect], db: &Database, branch: &str) {
    for effect in applied {
        let Ok(target) = db.get_ticket(&effect.target_id, branch) else {
            continue;
        };
        let indent = " ".repeat((effect.depth as usize + 1) * 2);
        let action = format_action_display(&effect.action);
        println!(
            "{indent}↳ {}: {} (auto: {})",
            target.slug, action, effect.automation_code
        );
    }
}

/// Re-stage ticket files modified by automations when they are already staged.
fn restage_applied_targets(
    repo_root: &Path,
    applied: &[AutomationEffect],
    db: &Database,
    branch: &str,
) {
    let Ok(staged) = staged_ticket_paths(repo_root) else {
        return;
    };
    if staged.is_empty() {
        return;
    }

    for effect in applied {
        let Ok(ticket) = db.get_ticket(&effect.target_id, branch) else {
            continue;
        };
        let rel = ticket
            .path
            .strip_prefix(repo_root)
            .unwrap_or(&ticket.path)
            .to_string_lossy()
            .to_string();
        if staged.contains(&rel) {
            let _ = std::process::Command::new("git")
                .args(["add", &rel])
                .current_dir(repo_root)
                .status();
        }
    }
}

fn staged_ticket_paths(repo_root: &Path) -> anyhow::Result<Vec<String>> {
    let output = std::process::Command::new("git")
        .args(["diff", "--cached", "--name-only", "--diff-filter=ACM"])
        .current_dir(repo_root)
        .output()?;
    if !output.status.success() {
        anyhow::bail!("git diff --cached failed");
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|p| p.ends_with(".task.md") || p.ends_with(".milestone.md"))
        .map(str::to_string)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ticketry_core::config::{Action, Target};

    #[test]
    fn print_line_uses_depth_indent() {
        let effect = AutomationEffect {
            target_id: "id".to_string(),
            action: Action::SetStatus {
                on: Target::Parent,
                relation: None,
                set_status: "done".to_string(),
            },
            automation_code: "auto-close-parent".to_string(),
            depth: 1,
        };
        let indent = " ".repeat((effect.depth as usize + 1) * 2);
        let action = format_action_display(&effect.action);
        let line = format!("{indent}↳ task-1: {action} (auto: auto-close-parent)");
        assert_eq!(line, "    ↳ task-1: done (auto: auto-close-parent)");
    }
}
