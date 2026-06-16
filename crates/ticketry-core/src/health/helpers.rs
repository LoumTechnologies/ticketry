use crate::workflow::TicketFields;
use crate::Ticket;

pub(crate) fn ticket_fields_from_db(ticket: &Ticket) -> TicketFields {
    let mut fields: TicketFields = std::collections::BTreeMap::new();

    // Core typed fields.
    fields.insert(
        "status".to_string(),
        serde_json::Value::String(ticket.status.clone()),
    );
    if let Some(ref assignee) = ticket.assignee {
        fields.insert(
            "assignee".to_string(),
            serde_json::Value::String(assignee.clone()),
        );
    }
    if let Some(ref priority) = ticket.priority {
        fields.insert(
            "priority".to_string(),
            serde_json::Value::String(priority.to_string()),
        );
    }
    fields.insert(
        "title".to_string(),
        serde_json::Value::String(ticket.title.clone()),
    );
    if let Some(ref tt) = ticket.ticket_type {
        fields.insert(
            "ticket_type".to_string(),
            serde_json::Value::String(tt.clone()),
        );
    }
    if let Some(ref plan) = ticket.plan {
        fields.insert("plan".to_string(), serde_json::Value::String(plan.clone()));
    }
    if let Some(ref fs) = ticket.final_summary {
        fields.insert(
            "final_summary".to_string(),
            serde_json::Value::String(fs.clone()),
        );
    }
    fields.insert(
        "is_milestone".to_string(),
        serde_json::Value::Bool(ticket.is_milestone),
    );
    if !ticket.labels.is_empty() {
        fields.insert(
            "labels".to_string(),
            serde_json::Value::Array(
                ticket
                    .labels
                    .iter()
                    .map(|l| serde_json::Value::String(l.clone()))
                    .collect(),
            ),
        );
    }
    fields.insert(
        "created_at".to_string(),
        serde_json::Value::String(ticket.created_at.to_rfc3339()),
    );
    fields.insert(
        "updated_at".to_string(),
        serde_json::Value::String(ticket.updated_at.to_rfc3339()),
    );

    // Arbitrary extra fields: serde_yaml::Value → serde_json::Value.
    // The DB stores these as JSON already; the round-trip is cheap and lossless
    // for all scalar types that workflow rules can inspect.
    for (key, yaml_val) in &ticket.extra {
        if let Ok(json_val) = serde_json::to_value(yaml_val) {
            if json_val != serde_json::Value::Null {
                fields.insert(key.clone(), json_val);
            }
        }
    }

    fields
}
