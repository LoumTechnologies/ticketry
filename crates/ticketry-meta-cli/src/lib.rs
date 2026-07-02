//! Column metadata helpers for file-manager integrations.

use serde::Serialize;
use ticketry_meta::TicketMeta;

/// Ticket column metadata for file-manager integrations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ColumnOutput {
    pub status: String,
    pub assignee: String,
    pub priority: String,
    pub labels: String,
}

/// Map parsed ticket metadata to the four Nautilus column values.
pub fn column_output(meta: &TicketMeta) -> ColumnOutput {
    ColumnOutput {
        status: meta.status.clone(),
        assignee: meta.assignee.clone().unwrap_or_default(),
        priority: meta
            .priority
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default(),
        labels: meta.labels.join(", "),
    }
}
