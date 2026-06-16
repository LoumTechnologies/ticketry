//! Lightweight ticket metadata reader for `.task.md` and `.milestone.md` files.
//!
//! Intended for file-manager integrations and other consumers that need
//! frontmatter fields (status, assignee, labels, priority, …) without
//! depending on the full ticketry index, git, or SQLite stack.

mod error;
mod meta;
mod parse;

pub use error::{Error, Result};
pub use meta::{AcItem, Priority, TicketMeta};
pub use parse::{is_ticket_path, parse_meta, read_meta, split_frontmatter};
