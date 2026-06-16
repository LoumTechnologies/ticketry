use rusqlite::types::Value;

use crate::error::{Error, Result};

/// Comparison operator for field filters.
#[derive(Debug, Clone, PartialEq)]
pub enum FilterOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// A filter on a ticket field — either a core column (status, title, priority, etc.)
/// or an arbitrary YAML frontmatter field (stored as JSON in `extra_json`).
#[derive(Debug, Clone)]
pub struct FieldFilter {
    pub key: String,
    pub op: FilterOp,
    pub value: String,
}

/// Sort specification for a field (core or extra).
#[derive(Debug, Clone)]
pub struct SortSpec {
    pub key: String,
    pub desc: bool,
}

/// Core ticket columns that can be filtered directly (not via extra_json).
const CORE_COLUMNS: &[&str] = &[
    "id",
    "slug",
    "status",
    "title",
    "assignee",
    "priority",
    "ticket_type",
];

impl FieldFilter {
    /// Parse a filter expression like `"effort<=3"`, `"status=done"`, `"priority>=high"`.
    pub fn parse(expr: &str) -> Result<Self> {
        let (key, op, value) = if let Some(pos) = expr.find("<=") {
            (&expr[..pos], FilterOp::Le, &expr[pos + 2..])
        } else if let Some(pos) = expr.find(">=") {
            (&expr[..pos], FilterOp::Ge, &expr[pos + 2..])
        } else if let Some(pos) = expr.find("!=") {
            (&expr[..pos], FilterOp::Ne, &expr[pos + 2..])
        } else if let Some(pos) = expr.find("<>") {
            (&expr[..pos], FilterOp::Ne, &expr[pos + 2..])
        } else if let Some(pos) = expr.find('<') {
            (&expr[..pos], FilterOp::Lt, &expr[pos + 1..])
        } else if let Some(pos) = expr.find('>') {
            (&expr[..pos], FilterOp::Gt, &expr[pos + 1..])
        } else if let Some(pos) = expr.find('=') {
            (&expr[..pos], FilterOp::Eq, &expr[pos + 1..])
        } else {
            return Err(Error::Parse(format!(
                "Invalid filter '{}': expected key=value, key<=value, etc.",
                expr
            )));
        };
        if key.is_empty() || value.is_empty() {
            return Err(Error::Parse(format!(
                "Invalid filter '{}': key and value must not be empty",
                expr
            )));
        }
        Ok(FieldFilter {
            key: key.to_string(),
            op,
            value: value.to_string(),
        })
    }

    /// Returns `true` if this field is a core column (not an extra JSON field).
    pub fn is_core(&self) -> bool {
        CORE_COLUMNS.contains(&self.key.as_str())
    }

    /// Build the SQL expression for this filter.
    /// Returns the SQL fragment and the parameter value.
    pub fn to_sql(&self, param_idx: usize) -> (String, Value) {
        let param = format!("?{}", param_idx);
        let lhs = if self.is_core() {
            format!("t.{}", self.key)
        } else {
            format!("json_extract(t.extra_json, '$.{}')", self.key)
        };
        let sql = match &self.op {
            FilterOp::Eq => format!("{} = {}", lhs, param),
            FilterOp::Ne => format!("({} != {} OR {} IS NULL)", lhs, param, lhs),
            FilterOp::Lt => format!("CAST({} AS REAL) < CAST({} AS REAL)", lhs, param),
            FilterOp::Le => format!("CAST({} AS REAL) <= CAST({} AS REAL)", lhs, param),
            FilterOp::Gt => format!("CAST({} AS REAL) > CAST({} AS REAL)", lhs, param),
            FilterOp::Ge => format!("CAST({} AS REAL) >= CAST({} AS REAL)", lhs, param),
        };
        (sql, Value::Text(self.value.clone()))
    }
}

impl SortSpec {
    /// Parse a sort expression like `"priority"` or `"-effort"` (descending).
    pub fn parse(expr: &str) -> Self {
        if let Some(key) = expr.strip_prefix('-') {
            SortSpec {
                key: key.to_string(),
                desc: true,
            }
        } else {
            SortSpec {
                key: expr.to_string(),
                desc: false,
            }
        }
    }

    /// Returns `true` if this field is a core column.
    pub fn is_core(&self) -> bool {
        CORE_COLUMNS.contains(&self.key.as_str())
    }

    /// Build the ORDER BY expression for this sort spec.
    pub fn to_order_sql(&self) -> String {
        let dir = if self.desc { "DESC" } else { "ASC" };
        if self.is_core() {
            format!("t.{} {} NULLS LAST, t.slug ASC", self.key, dir)
        } else {
            format!(
                "json_extract(t.extra_json, '$.{}') {} NULLS LAST, t.slug ASC",
                self.key, dir
            )
        }
    }
}

#[derive(Debug, Default)]
pub struct TicketFilter {
    /// Internal: filter by branch (not exposed via CLI; queries default to all branches).
    #[doc(hidden)]
    pub branch: Option<String>,
    pub status: Option<String>,
    pub assignee: Option<String>,
    pub milestone_id: Option<String>,
    pub label: Option<String>,
    pub parent_id: Option<String>,
    pub is_milestone: Option<bool>,
    pub ticket_type: Option<String>,
    /// Substring match against title and description (case-insensitive).
    pub search_query: Option<String>,
    /// Field-level filters (core columns or extra JSON fields).
    pub field_filters: Vec<FieldFilter>,
    /// Sort by a field (core column or extra JSON field, e.g. "priority" or "-effort").
    pub sort_by: Option<SortSpec>,
}

/// Resolved slug display information for a branch.
/// Maps IDs to slugs and tracks which slugs are ambiguous (collisions).
#[derive(Debug, Clone)]
pub struct SlugDisplay {
    pub map: std::collections::HashMap<String, String>,
    pub collisions: std::collections::HashSet<String>,
}

impl SlugDisplay {
    /// Resolve a ticket ID to its display form: slug if unique, ID if ambiguous.
    pub fn resolve(&self, id: &str) -> String {
        if let Some(slug) = self.map.get(id) {
            if self.collisions.contains(slug) {
                id.to_string()
            } else {
                slug.clone()
            }
        } else {
            id.to_string()
        }
    }
}
