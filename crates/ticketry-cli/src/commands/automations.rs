use ticketry_core::{
    workflow::{
        run_automations_after_mutation, ticket_to_fields, AutomationEffect, AutomationEvent,
    },
    Config, Database, TicketFilter,
};

/// Fire configured workflow automations after a successful status mutation and
/// print the legacy auto-derive messages for the built-in rollup automations.
pub fn fire_after_status_change(ticket_id: &str, config: &Config, db: &Database, branch: &str) {
    if config.workflow.automations.is_empty() {
        return;
    }

    let Ok(ticket) = db.get_ticket(ticket_id, branch) else {
        return;
    };

    let event = AutomationEvent::StatusBecame {
        new_status: ticket.status.clone(),
    };
    let fields = ticket_to_fields(&ticket);

    match run_automations_after_mutation(
        ticket_id,
        &fields,
        &event,
        &config.workflow.automations,
        db,
        branch,
        config,
    ) {
        Ok(applied) => print_applied_automations(&applied, db, branch),
        Err(e) => eprintln!("Warning: automations failed: {e}"),
    }
}

fn print_applied_automations(applied: &[AutomationEffect], db: &Database, branch: &str) {
    for effect in applied {
        match effect.automation_code.as_str() {
            "auto-close-parent" => {
                if let Ok(parent) = db.get_ticket(&effect.target_id, branch) {
                    let child_count = db
                        .query_tickets(&TicketFilter {
                            branch: Some(branch.to_string()),
                            parent_id: Some(effect.target_id.clone()),
                            ..Default::default()
                        })
                        .map(|children| children.len())
                        .unwrap_or(0);
                    println!(
                        "  ↳ Parent {} auto-closed (all {} children done)",
                        parent.slug, child_count
                    );
                }
            }
            "auto-close-milestone" => {
                if let Ok(milestone) = db.get_ticket(&effect.target_id, branch) {
                    println!(
                        "  ↳ Milestone {} auto-closed (all tickets done)",
                        milestone.slug
                    );
                }
            }
            _ => {}
        }
    }
}
