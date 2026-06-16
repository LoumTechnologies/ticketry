use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use chrono::Utc;
use tempfile::TempDir;
use ticketry_core::config::{StatusConfig, TicketConfig, WorkflowConfig};
use ticketry_core::{Config, Database, Ticket, TicketTypeConfig};

use crate::rpc::Server;

pub(crate) fn test_config() -> Config {
    Config {
        statuses: StatusConfig {
            list: vec![
                "todo".into(),
                "in-progress".into(),
                "done".into(),
                "archived".into(),
            ],
            default: "todo".into(),
            terminal: vec!["done".into(), "archived".into()],
        },
        ticket: TicketConfig::default(),
        ticket_types: vec![TicketTypeConfig {
            name: "task".into(),
            prefix: "task".into(),
            allowed_children: vec![],
            allowed_parents: vec![],
            fields: vec![],
            relations: vec![],
            body_rules: vec![],
        }],
        workflow: WorkflowConfig {
            rules: vec![],
            automations: vec![],
        },
    }
}

pub(crate) fn mk_ticket(id: &str, slug: &str, branch: &str, status: &str, path: PathBuf) -> Ticket {
    Ticket {
        id: id.to_string(),
        slug: slug.to_string(),
        status: status.to_string(),
        parent_id: None,
        is_milestone: false,
        title: format!("Ticket {slug}"),
        assignee: None,
        labels: vec![],
        milestones: vec![],
        relations: BTreeMap::new(),
        depends_on: vec![],
        priority: None,
        acceptance_criteria: vec![],
        plan: None,
        notes: vec![],
        final_summary: None,
        references: vec![],
        ticket_type: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        extra: HashMap::new(),
        path,
        branch: branch.to_string(),
        description: String::new(),
    }
}

pub(crate) struct TestServer {
    pub _dir: TempDir,
    pub server: Server,
    pub branch: String,
}

impl TestServer {
    pub fn new() -> Self {
        let dir = TempDir::new().expect("tempdir");
        let repo_root = dir.path().to_path_buf();
        let db_path = repo_root.join(".ticketry").join("index.db");
        let db = Database::open(&db_path).expect("open db");
        let branch = "main".to_string();
        let server = Server {
            repo_root,
            config: test_config(),
            db,
        };
        Self {
            _dir: dir,
            server,
            branch,
        }
    }

    pub fn insert_ticket(&mut self, ticket: Ticket) {
        self.server.db.upsert_ticket(&ticket).expect("upsert");
    }
}
