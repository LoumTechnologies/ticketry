use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Parse error: {0}")]
    Parse(String),

    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("Git error: {0}")]
    Git(#[from] git2::Error),

    #[error("Config error: {0}")]
    Config(String),

    #[error("Ticket not found: {0}")]
    NotFound(String),

    #[error("Invalid ticket ID: {0}")]
    InvalidId(String),

    #[error("Invalid status '{status}': must be one of {valid:?}")]
    InvalidStatus { status: String, valid: Vec<String> },

    #[error("Field '{0}' is derived from the file path and must not appear in YAML frontmatter")]
    PathFieldInFrontmatter(String),

    #[error("Circular dependency detected: {0}")]
    CircularDependency(String),

    #[error("YAML error: {0}")]
    Yaml(#[from] serde_yaml::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("TOML error: {0}")]
    Toml(#[from] toml::de::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
