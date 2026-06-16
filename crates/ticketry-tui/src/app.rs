use std::collections::HashMap;

use anyhow::Result;
use ratatui::widgets::ListState;
use ticketry_core::{
    git, Config, Database, Ticket, TicketFilter,
};

use crate::theme::{load_theme, Theme};

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum Mode {
    Normal,
    Filter,
    ConfirmDelete,
    Help,
    Settings,
}

pub(crate) struct App {
    pub(crate) tickets: Vec<Ticket>,
    pub(crate) list_state: ListState,
    pub(crate) detail_scroll: u16,
    pub(crate) config: Config,
    pub(crate) db: Database,
    pub(crate) branch: String,
    pub(crate) repo_root: std::path::PathBuf,
    pub(crate) filter: String,
    pub(crate) mode: Mode,
    pub(crate) message: String,
    pub(crate) message_ttl: u8,
    pub(crate) theme: Theme,
    pub(crate) cycle_ids: std::collections::HashSet<String>,
    pub(crate) divergent_ids: std::collections::HashSet<String>,
    pub(crate) branch_states: HashMap<String, Vec<(String, String)>>,
    pub(crate) help_scroll: u16,
}

const MESSAGE_TTL: u8 = 40; // ~10 s at 250ms poll

impl App {
    pub(crate) fn open() -> Result<Self> {
        let cwd = std::env::current_dir()?;
        let repo_root = git::find_repo_root(&cwd)?;
        let config = Config::load(&repo_root)?;
        let db = Database::open(&repo_root.join(".ticketry").join("index.db"))?;
        let branch = git::current_branch(&repo_root)?;

        let mut app = Self {
            tickets: vec![],
            list_state: ListState::default(),
            detail_scroll: 0,
            config,
            db,
            branch,
            repo_root: repo_root.clone(),
            filter: String::new(),
            mode: Mode::Normal,
            message: String::new(),
            message_ttl: 0,
            theme: load_theme(&repo_root),
            cycle_ids: std::collections::HashSet::new(),
            divergent_ids: std::collections::HashSet::new(),
            branch_states: HashMap::new(),
            help_scroll: 0,
        };
        if let Err(e) = ticketry_core::reindex_branch(&app.db, &app.repo_root, &app.branch) {
            app.set_message(&format!("⚠ reindex failed: {e}"));
        }
        ticketry_web::start_background();
        app.reload()?;
        Ok(app)
    }

    pub(crate) fn set_message(&mut self, msg: &str) {
        self.message = msg.to_string();
        self.message_ttl = MESSAGE_TTL;
    }

    pub(crate) fn tick_message(&mut self) {
        if self.message_ttl > 0 {
            self.message_ttl -= 1;
            if self.message_ttl == 0 {
                self.message.clear();
            }
        }
    }

    pub(crate) fn reload(&mut self) -> Result<()> {
        self.tickets = self.db.query_tickets(&TicketFilter {
            branch: Some(self.branch.clone()),
            ..Default::default()
        })?;
        self.cycle_ids = self.db.find_cycle_ids_and_affected(&self.branch)?;
        self.divergent_ids = self.db.find_divergent_ticket_ids()?;
        self.branch_states.clear();
        for t in &self.tickets {
            if self.divergent_ids.contains(&t.id) {
                if let Ok(states) = self.db.get_ticket_branch_states(&t.id) {
                    self.branch_states.insert(t.id.clone(), states);
                }
            }
        }
        if self.tickets.is_empty() {
            self.list_state.select(None);
        } else if self.list_state.selected().is_none() {
            self.list_state.select(Some(0));
        }
        // Reset detail scroll on reload to avoid showing off-screen content
        self.detail_scroll = 0;
        Ok(())
    }

    pub(crate) fn selected_ticket(&self) -> Option<&Ticket> {
        self.list_state
            .selected()
            .and_then(|i| self.visible_tickets().get(i).copied())
    }

    pub(crate) fn visible_tickets(&self) -> Vec<&Ticket> {
        if self.filter.is_empty() {
            self.tickets.iter().collect()
        } else {
            let q = self.filter.to_lowercase();
            self.tickets
                .iter()
                .filter(|t| {
                    t.id.to_lowercase().contains(&q)
                        || t.title.to_lowercase().contains(&q)
                        || t.status.to_lowercase().contains(&q)
                })
                .collect()
        }
    }

    pub(crate) fn visible_count(&self) -> usize {
        self.visible_tickets().len()
    }

    pub(crate) fn move_status(&self, ticket: &Ticket) -> Option<&str> {
        let statuses = &self.config.statuses.list;
        let cur_idx = statuses.iter().position(|s| s == &ticket.status)?;
        Some(&statuses[(cur_idx + 1) % statuses.len()])
    }
}
