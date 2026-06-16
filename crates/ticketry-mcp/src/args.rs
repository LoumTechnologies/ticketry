use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_json::Value;

pub(crate) fn deserialize_args<T: for<'de> Deserialize<'de>>(value: &Value) -> Result<T> {
    T::deserialize(value).with_context(|| "Invalid tool arguments")
}

pub(crate) fn require_non_empty(field: &str, value: &str) -> Result<()> {
    if value.is_empty() {
        bail!("Missing required argument: {field}");
    }
    Ok(())
}

fn default_list_mode() -> String {
    "all".to_string()
}

#[derive(Debug, Deserialize)]
pub(crate) struct ListTicketsArgs {
    #[serde(default = "default_list_mode")]
    pub mode: String,
    pub status: Option<String>,
    pub assignee: Option<String>,
    pub milestone: Option<String>,
    pub label: Option<String>,
    pub query: Option<String>,
}

impl ListTicketsArgs {
    pub(crate) fn from_value(value: &Value) -> Result<Self> {
        let args: Self = deserialize_args(value)?;
        match args.mode.as_str() {
            "all" | "next" | "blocked" => Ok(args),
            other => bail!("Invalid mode '{other}'. Valid modes: all, next, blocked"),
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct TicketIdArgs {
    pub id: String,
}

impl TicketIdArgs {
    pub(crate) fn from_value(value: &Value) -> Result<Self> {
        let args: Self = deserialize_args(value)?;
        require_non_empty("id", &args.id)?;
        Ok(args)
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct CreateTicketArgs {
    #[serde(default)]
    pub title: String,
    pub status: Option<String>,
    pub parent: Option<String>,
    #[serde(default)]
    pub milestones: Vec<String>,
    #[serde(default)]
    pub depends_on: Vec<String>,
    pub path: Option<String>,
    pub ticket_type: Option<String>,
}

impl CreateTicketArgs {
    pub(crate) fn from_value(value: &Value) -> Result<Self> {
        deserialize_args(value)
    }

    pub(crate) fn title_or_default(&self) -> &str {
        if self.title.is_empty() {
            "Untitled"
        } else {
            &self.title
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct SetStatusArgs {
    pub id: String,
    pub status: String,
}

impl SetStatusArgs {
    pub(crate) fn from_value(value: &Value) -> Result<Self> {
        let args: Self = deserialize_args(value)?;
        require_non_empty("id", &args.id)?;
        require_non_empty("status", &args.status)?;
        Ok(args)
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct CreateMilestoneArgs {
    #[serde(default)]
    pub title: String,
    pub status: Option<String>,
}

impl CreateMilestoneArgs {
    pub(crate) fn from_value(value: &Value) -> Result<Self> {
        deserialize_args(value)
    }

    pub(crate) fn title_or_default(&self) -> &str {
        if self.title.is_empty() {
            "Untitled milestone"
        } else {
            &self.title
        }
    }
}

#[derive(Debug, Deserialize, Default)]
pub(crate) struct BoardArgs {
    pub milestone: Option<String>,
    #[serde(default)]
    pub include_archived: bool,
}

impl BoardArgs {
    pub(crate) fn from_value(value: &Value) -> Result<Self> {
        deserialize_args(value)
    }
}

#[derive(Debug)]
pub(crate) struct FindTicketCommitsArgs {
    pub ids: Vec<String>,
    pub max_count: Option<usize>,
}

impl FindTicketCommitsArgs {
    pub(crate) fn from_value(value: &Value) -> Result<Self> {
        let ids = if let Some(arr) = value["ids"].as_array() {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        } else if let Some(s) = value["id"].as_str() {
            if s.is_empty() {
                vec![]
            } else {
                vec![s.to_string()]
            }
        } else {
            vec![]
        };
        if ids.is_empty() {
            bail!("At least one ticket ID or slug is required");
        }
        let max_count = value["max_count"].as_u64().map(|n| n as usize);
        Ok(Self { ids, max_count })
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct ThreadShowArgs {
    pub id: String,
    pub agent: Option<String>,
}

impl ThreadShowArgs {
    pub(crate) fn from_value(value: &Value) -> Result<Self> {
        let args: Self = deserialize_args(value)?;
        require_non_empty("id", &args.id)?;
        Ok(args)
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct EmptyArgs;

impl EmptyArgs {
    pub(crate) fn from_value(_value: &Value) -> Result<Self> {
        Ok(Self)
    }
}
