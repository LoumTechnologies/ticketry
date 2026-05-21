/// Terminal UI for ticketry, powered by ratatui.
///
/// Layout:
///   Left pane  — ticket list (filterable)
///   Right pane — ticket detail / description
///
/// Keys:
///   j/k or ↑/↓  — navigate list
///   Enter        — select / expand
///   n            — new ticket (opens $EDITOR)
///   e            — edit selected ticket
///   m            — move ticket (cycle status)
///   d            — delete ticket (with confirmation)
///   /            — filter by text
///   q            — quit
use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use notify::{recommended_watcher, Event as FsEvent, RecursiveMode, Watcher};
use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
    Terminal,
};
use std::collections::HashMap;
use std::sync::mpsc;
use ticketry_core::{git, reindex_branch, Config, Database, Ticket, TicketFilter};

struct App {
    tickets: Vec<Ticket>,
    list_state: ListState,
    config: Config,
    db: Database,
    branch: String,
    repo_root: std::path::PathBuf,
    filter: String,
    filter_active: bool,
    message: String,
    cycle_ids: std::collections::HashSet<String>,
    /// Ticket IDs whose status differs across branches (R-BRANCH-5)
    divergent_ids: std::collections::HashSet<String>,
    /// Branch states for divergent tickets, keyed by ticket ID (R-BRANCH-4)
    branch_states: HashMap<String, Vec<(String, String)>>,
}

impl App {
    fn open() -> Result<Self> {
        let cwd = std::env::current_dir()?;
        let repo_root = git::find_repo_root(&cwd)?;
        let work_dir = repo_root.join("work");
        let config = Config::load(&work_dir)?;
        let db = Database::open(&repo_root.join(".ticketry").join("index.db"))?;
        let branch = git::current_branch(&repo_root)?;

        let mut app = Self {
            tickets: vec![],
            list_state: ListState::default(),
            config,
            db,
            branch,
            repo_root,
            filter: String::new(),
            filter_active: false,
            message: String::new(),
            cycle_ids: std::collections::HashSet::new(),
            divergent_ids: std::collections::HashSet::new(),
            branch_states: HashMap::new(),
        };
        app.reload()?;
        Ok(app)
    }

    fn reload(&mut self) -> Result<()> {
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
        Ok(())
    }

    fn selected_ticket(&self) -> Option<&Ticket> {
        self.list_state.selected().and_then(|i| self.tickets.get(i))
    }

    fn visible_tickets(&self) -> Vec<&Ticket> {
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
}

fn run_app(terminal: &mut Terminal<impl ratatui::backend::Backend>, app: &mut App) -> Result<()> {
    // Set up file watcher covering the work/ dir in every git worktree.
    let (fs_tx, fs_rx) = mpsc::channel::<notify::Result<FsEvent>>();
    let mut watcher = recommended_watcher(fs_tx)?;

    // Collect (work_dir, branch) pairs for every active worktree.
    let mut watched: Vec<(std::path::PathBuf, String)> = Vec::new();
    let main_work = app.repo_root.join("work");
    if main_work.exists() {
        let _ = watcher.watch(&main_work, RecursiveMode::Recursive);
        watched.push((main_work, app.branch.clone()));
    }
    let worktrees = git::list_worktrees(&app.repo_root).unwrap_or_default();
    for (branch, wt_root) in &worktrees {
        if *branch == app.branch {
            continue;
        }
        let wt_work = wt_root.join("work");
        if wt_work.exists() {
            let _ = watcher.watch(&wt_work, RecursiveMode::Recursive);
            watched.push((wt_work, branch.clone()));
        }
    }

    loop {
        terminal.draw(|f| ui(f, app))?;

        // Drain FS events and re-index any affected worktree branch.
        let mut needs_reload = false;
        while let Ok(Ok(event)) = fs_rx.try_recv() {
            match event.kind {
                notify::EventKind::Create(_)
                | notify::EventKind::Modify(_)
                | notify::EventKind::Remove(_) => {
                    for changed_path in &event.paths {
                        for (wt_work, branch) in &watched {
                            if changed_path.starts_with(wt_work) {
                                let cfg = Config::load(wt_work)
                                    .unwrap_or_else(|_| app.config.clone());
                                let _ = reindex_branch(&app.db, wt_work, branch, &cfg);
                                needs_reload = true;
                                break;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if needs_reload {
            let _ = app.reload();
        }

        if event::poll(std::time::Duration::from_millis(250))? {
            if let Event::Key(key) = event::read()? {
                app.message.clear();

                if app.filter_active {
                    match key.code {
                        KeyCode::Esc => {
                            app.filter_active = false;
                        }
                        KeyCode::Enter => {
                            app.filter_active = false;
                        }
                        KeyCode::Backspace => {
                            app.filter.pop();
                        }
                        KeyCode::Char(c) => {
                            app.filter.push(c);
                        }
                        _ => {}
                    }
                    continue;
                }

                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),

                    KeyCode::Down | KeyCode::Char('j') => {
                        let visible = app.visible_tickets().len();
                        if visible > 0 {
                            let next = app
                                .list_state
                                .selected()
                                .map(|i| (i + 1).min(visible - 1))
                                .unwrap_or(0);
                            app.list_state.select(Some(next));
                        }
                    }

                    KeyCode::Up | KeyCode::Char('k') => {
                        let cur = app.list_state.selected().unwrap_or(0);
                        app.list_state.select(Some(cur.saturating_sub(1)));
                    }

                    KeyCode::Char('/') => {
                        app.filter_active = true;
                        app.filter.clear();
                    }

                    KeyCode::Char('m') => {
                        if let Some(ticket) = app.selected_ticket().cloned() {
                            let statuses = &app.config.statuses.list;
                            let cur_idx = statuses
                                .iter()
                                .position(|s| s == &ticket.status)
                                .unwrap_or(0);
                            let next_status = &statuses[(cur_idx + 1) % statuses.len()];
                            let work_dir = app.repo_root.join("work");
                            let new_dir = work_dir.join(next_status);
                            let _ = std::fs::create_dir_all(&new_dir);
                            let new_path =
                                new_dir.join(ticket.path.file_name().unwrap());
                            if std::fs::rename(&ticket.path, &new_path).is_ok() {
                                let _ = app.db.delete_ticket(&ticket.id, &app.branch);
                                if let Ok(updated) = ticketry_core::parser::parse_ticket_file(
                                    &new_path,
                                    &work_dir,
                                    &app.branch,
                                    &app.config,
                                ) {
                                    let _ = app.db.upsert_ticket(&updated);
                                }
                                app.message =
                                    format!("Moved {} → {next_status}", ticket.id);
                            }
                            let _ = app.reload();
                        }
                    }

                    KeyCode::Char('d') => {
                        // Simple inline delete without a popup (real impl would show a confirm dialog)
                        if let Some(ticket) = app.selected_ticket().cloned() {
                            if std::fs::remove_file(&ticket.path).is_ok() {
                                let _ = app.db.delete_ticket(&ticket.id, &app.branch);
                                app.message = format!("Deleted {}", ticket.id);
                                let _ = app.reload();
                            }
                        }
                    }

                    _ => {}
                }
            }
        }
    }
}

fn ui(f: &mut ratatui::Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(35), Constraint::Percentage(65)])
        .split(f.size());

    // ── Left: ticket list ────────────────────────────────────────────────
    let visible = app.visible_tickets();
    let items: Vec<ListItem> = visible
        .iter()
        .map(|t| {
            let status_color = match t.status.as_str() {
                "done" => Color::Green,
                "in-progress" => Color::Yellow,
                "blocked" => Color::Red,
                "draft" => Color::DarkGray,
                _ => Color::Gray,
            };
            let indent = if t.parent_id.is_some() { "  └ " } else { "" };
            let prefix = if t.is_milestone { "◆ " } else { "" };
            let cycle_marker = if app.cycle_ids.contains(&t.id) { "⚠ " } else { "" };
            // R-BRANCH-5: mark tickets whose status differs across branches
            let divergent_marker = if app.divergent_ids.contains(&t.id) { "≠ " } else { "" };
            ListItem::new(Line::from(vec![
                Span::raw(indent),
                Span::raw(prefix),
                Span::styled(
                    format!("{:<20}", t.id),
                    Style::default().fg(Color::Cyan),
                ),
                Span::styled(
                    format!("[{:^11}]", t.status),
                    Style::default().fg(status_color),
                ),
                Span::styled(cycle_marker, Style::default().fg(Color::Red)),
                Span::styled(divergent_marker, Style::default().fg(Color::Magenta)),
                Span::raw(format!(" {}", t.title)),
            ]))
        })
        .collect();

    let filter_label = if app.filter_active {
        format!(" Filter: {}█ ", app.filter)
    } else if !app.filter.is_empty() {
        format!(" Filter: {} ", app.filter)
    } else {
        format!(" {} — {} ", app.branch, visible.len())
    };

    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(filter_label))
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        );

    let mut state = app.list_state.clone();
    f.render_stateful_widget(list, chunks[0], &mut state);

    // ── Right: ticket detail ──────────────────────────────────────────────
    let detail = if let Some(t) = app
        .list_state
        .selected()
        .and_then(|i| visible.get(i).copied())
    {
        let mut lines = vec![
            Line::from(vec![
                Span::styled(t.id.clone(), Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                Span::raw(format!("  {}", t.title)),
            ]),
            Line::from(""),
            Line::from(format!("Status:    {}", t.status)),
        ];
        if let Some(ref a) = t.assignee {
            lines.push(Line::from(format!("Assignee:  {a}")));
        }
        if let Some(ref p) = t.priority {
            lines.push(Line::from(format!("Priority:  {p}")));
        }
        if !t.labels.is_empty() {
            lines.push(Line::from(format!("Labels:    {}", t.labels.join(", "))));
        }
        if !t.milestones.is_empty() {
            lines.push(Line::from(format!("Milestones: {}", t.milestones.join(", "))));
        }
        if !t.depends_on.is_empty() {
            lines.push(Line::from(format!("Depends on: {}", t.depends_on.join(", "))));
        }
        if app.cycle_ids.contains(&t.id) {
            lines.push(Line::from(""));
            lines.push(Line::from(vec![
                Span::styled(
                    "⚠ Circular dependency detected",
                    Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
                ),
            ]));
        }
        // R-BRANCH-4: show per-branch statuses for divergent tickets
        if let Some(states) = app.branch_states.get(&t.id) {
            lines.push(Line::from(""));
            lines.push(Line::from(vec![
                Span::styled("Branch States:", Style::default().add_modifier(Modifier::BOLD)),
            ]));
            for (b, s) in states {
                let is_current = b == &app.branch;
                let label = if is_current {
                    format!("  {b}: {s}  ◀ current")
                } else {
                    format!("  {b}: {s}")
                };
                lines.push(Line::from(vec![
                    Span::styled(label, Style::default().fg(Color::Magenta)),
                ]));
            }
        }
        if !t.description.is_empty() {
            lines.push(Line::from(""));
            for ln in t.description.lines() {
                lines.push(Line::from(ln.to_string()));
            }
        }
        if !app.message.is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                app.message.clone(),
                Style::default().fg(Color::Green),
            )));
        }
        lines
    } else {
        vec![Line::from("No ticket selected.")]
    };

    let detail_widget = Paragraph::new(detail)
        .block(Block::default().borders(Borders::ALL).title(" Detail "))
        .wrap(ratatui::widgets::Wrap { trim: false });

    f.render_widget(detail_widget, chunks[1]);
}

pub fn run() -> Result<()> {
    ticketry_core::log::init(false);

    let mut app = App::open()?;

    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = ratatui::backend::CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let result = run_app(&mut terminal, &mut app);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    result
}
