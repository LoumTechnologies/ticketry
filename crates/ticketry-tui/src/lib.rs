/// Terminal UI for ticketry, powered by ratatui.
///
/// Layout:
///   Left pane  — ticket list (filterable)
///   Right pane — ticket detail / description
///   Footer     — keybinding hints (context-sensitive)
///
/// Keys:
///   ↑↓ / jk    — navigate list
///   ←→         — scroll detail left/right
///   Home/End   — top / bottom of list
///   PgUp/PgDn  — page up / down in list
///   Ctrl+↑↓    — scroll detail
///   Enter      — select / confirm
///   Delete     — delete selected ticket (with confirmation)
///   Backspace  — back / cancel
///   m          — move ticket (cycle status)
///   /          — filter tickets by title/id/status
///   ?          — show help
///   q          — quit
use anyhow::Result;
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEvent, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use notify::{recommended_watcher, Event as FsEvent, RecursiveMode, Watcher};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
    Frame, Terminal,
};
use std::collections::HashMap;
use std::sync::mpsc;
use ticketry_core::{
    git, parser, reindex_branch, resolve_transclusions, Config, Database, Ticket, TicketFilter,
};

// ── Theme ─────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemeName {
    Dark,
    Light,
}

impl ThemeName {
    fn next(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }
}

/// Colors for a theme. All colours are chosen for readability on both
/// dark-background and light-background terminals.
#[allow(dead_code)]
#[derive(Clone, Copy)]
struct Theme {
    name: ThemeName,
    text: Color,
    text_dim: Color,
    accent: Color,
    accent_dim: Color,
    code_bg: Color,
    code_fg: Color,
    surface: Color,
    surface_border: Color,
    selection_bg: Color,
    footer_bg: Color,
    footer_fg: Color,
    heading: Color,
    muted: Color,
}

impl Theme {
    fn dark() -> Self {
        Self {
            name: ThemeName::Dark,
            text: Color::White,
            text_dim: Color::DarkGray,
            accent: Color::Cyan,
            accent_dim: Color::Rgb(0, 120, 120),
            code_bg: Color::Rgb(50, 50, 55),
            code_fg: Color::Rgb(255, 200, 100),
            surface: Color::Rgb(20, 22, 24),
            surface_border: Color::DarkGray,
            selection_bg: Color::Rgb(60, 60, 65),
            footer_bg: Color::Rgb(30, 30, 35),
            footer_fg: Color::Gray,
            heading: Color::Cyan,
            muted: Color::Rgb(100, 100, 110),
        }
    }

    fn light() -> Self {
        Self {
            name: ThemeName::Light,
            text: Color::Rgb(20, 22, 26),
            text_dim: Color::Rgb(140, 140, 150),
            accent: Color::Rgb(0, 90, 180),
            accent_dim: Color::Rgb(60, 120, 200),
            code_bg: Color::Rgb(235, 235, 240),
            code_fg: Color::Rgb(180, 50, 60),
            surface: Color::Rgb(248, 248, 252),
            surface_border: Color::Rgb(200, 200, 210),
            selection_bg: Color::Rgb(210, 215, 225),
            footer_bg: Color::Rgb(230, 230, 240),
            footer_fg: Color::Rgb(100, 100, 115),
            heading: Color::Rgb(0, 70, 150),
            muted: Color::Rgb(160, 165, 175),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum Mode {
    Normal,
    Filter,
    ConfirmDelete,
    Help,
    Settings,
}

struct App {
    tickets: Vec<Ticket>,
    list_state: ListState,
    detail_scroll: u16,
    config: Config,
    db: Database,
    branch: String,
    repo_root: std::path::PathBuf,
    filter: String,
    mode: Mode,
    message: String,
    message_ttl: u8,
    theme: Theme,
    cycle_ids: std::collections::HashSet<String>,
    divergent_ids: std::collections::HashSet<String>,
    branch_states: HashMap<String, Vec<(String, String)>>,
    help_scroll: u16,
}

const MESSAGE_TTL: u8 = 40; // ~10 s at 250ms poll

impl App {
    fn open() -> Result<Self> {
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

    fn set_message(&mut self, msg: &str) {
        self.message = msg.to_string();
        self.message_ttl = MESSAGE_TTL;
    }

    fn tick_message(&mut self) {
        if self.message_ttl > 0 {
            self.message_ttl -= 1;
            if self.message_ttl == 0 {
                self.message.clear();
            }
        }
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
        // Reset detail scroll on reload to avoid showing off-screen content
        self.detail_scroll = 0;
        Ok(())
    }

    fn selected_ticket(&self) -> Option<&Ticket> {
        self.list_state
            .selected()
            .and_then(|i| self.visible_tickets().get(i).copied())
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

    fn visible_count(&self) -> usize {
        self.visible_tickets().len()
    }

    fn move_status(&self, ticket: &Ticket) -> Option<&str> {
        let statuses = &self.config.statuses.list;
        let cur_idx = statuses.iter().position(|s| s == &ticket.status)?;
        Some(&statuses[(cur_idx + 1) % statuses.len()])
    }
}

// ── Key dispatch ──────────────────────────────────────────────────────────────

fn handle_input(app: &mut App, key: KeyEvent) -> bool {
    // Ctrl-C always quits.
    if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
        return true;
    }

    // If Ctrl is held but it's not Ctrl-C, check for detail-scroll chord.
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        match key.code {
            KeyCode::Up => {
                app.detail_scroll = app.detail_scroll.saturating_sub(5);
                return false;
            }
            KeyCode::Down => {
                app.detail_scroll = app.detail_scroll.saturating_add(5);
                return false;
            }
            _ => {}
        }
    }

    match app.mode {
        Mode::Normal => handle_normal(app, key),
        Mode::Filter => handle_filter(app, key),
        Mode::ConfirmDelete => handle_confirm_delete(app, key),
        Mode::Help => handle_help(app, key),
        Mode::Settings => handle_settings(app, key),
    }
}

fn handle_normal(app: &mut App, key: KeyEvent) -> bool {
    match key.code {
        // ── Quit ───────────────────────────────────────────────────
        KeyCode::Char('q') => return true,

        // ── List navigation (arrow keys + vim keys) ────────────────
        KeyCode::Down => {
            let len = app.visible_count();
            if len > 0 {
                let cur = app.list_state.selected().unwrap_or(0);
                app.list_state.select(Some((cur + 1).min(len - 1)));
                app.detail_scroll = 0;
            }
        }
        KeyCode::Up => {
            let cur = app.list_state.selected().unwrap_or(0);
            app.list_state.select(Some(cur.saturating_sub(1)));
            app.detail_scroll = 0;
        }
        KeyCode::Right => {
            app.detail_scroll = app.detail_scroll.saturating_add(1);
        }
        KeyCode::Left => {
            app.detail_scroll = app.detail_scroll.saturating_sub(1);
        }

        // ── Vim-style list navigation ──────────────────────────────
        KeyCode::Char('j') => {
            let len = app.visible_count();
            if len > 0 {
                let cur = app.list_state.selected().unwrap_or(0);
                app.list_state.select(Some((cur + 1).min(len - 1)));
                app.detail_scroll = 0;
            }
        }
        KeyCode::Char('k') => {
            let cur = app.list_state.selected().unwrap_or(0);
            app.list_state.select(Some(cur.saturating_sub(1)));
            app.detail_scroll = 0;
        }
        KeyCode::Char('J') => {
            app.detail_scroll = app.detail_scroll.saturating_add(1);
        }
        KeyCode::Char('K') => {
            app.detail_scroll = app.detail_scroll.saturating_sub(1);
        }

        // ── Jump to top / bottom ───────────────────────────────────
        KeyCode::Home => {
            if app.visible_count() > 0 {
                app.list_state.select(Some(0));
                app.detail_scroll = 0;
            }
        }
        KeyCode::End => {
            let len = app.visible_count();
            if len > 0 {
                app.list_state.select(Some(len - 1));
                app.detail_scroll = 0;
            }
        }

        // ── Page up / down ─────────────────────────────────────────
        KeyCode::PageDown => {
            let len = app.visible_count();
            if len > 0 {
                let cur = app.list_state.selected().unwrap_or(0);
                app.list_state.select(Some((cur + 10).min(len - 1)));
                app.detail_scroll = 0;
            }
        }
        KeyCode::PageUp => {
            let cur = app.list_state.selected().unwrap_or(0);
            app.list_state.select(Some(cur.saturating_sub(10)));
            app.detail_scroll = 0;
        }

        // ── Back / cancel ──────────────────────────────────────────
        KeyCode::Esc | KeyCode::Backspace => {
            // Clear filter if active, otherwise do nothing.
            if !app.filter.is_empty() {
                app.filter.clear();
                if app.visible_count() > 0 {
                    app.list_state.select(Some(0));
                }
                app.detail_scroll = 0;
            }
        }

        // ── Delete ─────────────────────────────────────────────────
        KeyCode::Delete => {
            if app.selected_ticket().is_some() {
                app.mode = Mode::ConfirmDelete;
            }
        }
        KeyCode::Char('d') => {
            if app.selected_ticket().is_some() {
                app.mode = Mode::ConfirmDelete;
            }
        }

        // ── Move ticket ────────────────────────────────────────────
        KeyCode::Char('m') => {
            if let Some(ticket) = app.selected_ticket().cloned() {
                if let Some(next_status) = app.move_status(&ticket) {
                    let next_status = next_status.to_string();
                    if parser::set_status_in_frontmatter(&ticket.path, &next_status).is_ok() {
                        if let Ok(updated) = parser::parse_ticket_file(&ticket.path, &app.branch) {
                            let _ = app.db.upsert_ticket(&updated);
                        }
                        app.set_message(&format!("Moved {} → {}", ticket.id, next_status));
                        app.detail_scroll = 0;
                    }
                    let _ = app.reload();
                }
            }
        }

        // ── Settings ────────────────────────────────────────────────
        KeyCode::Char('s') => {
            app.mode = Mode::Settings;
        }

        // ── Help ───────────────────────────────────────────────────
        KeyCode::Char('?') => {
            app.mode = Mode::Help;
            app.help_scroll = 0;
        }

        _ => {}
    }
    false
}

fn handle_filter(app: &mut App, key: KeyEvent) -> bool {
    match key.code {
        // Confirm filter.
        KeyCode::Enter => {
            app.mode = Mode::Normal;
            app.detail_scroll = 0;
            if app.visible_count() > 0 {
                app.list_state.select(Some(0));
            }
        }
        // Cancel filter.
        KeyCode::Esc => {
            app.mode = Mode::Normal;
            app.filter.clear();
            if app.visible_count() > 0 {
                app.list_state.select(Some(0));
            }
            app.detail_scroll = 0;
        }
        // Erase last char.
        KeyCode::Backspace => {
            app.filter.pop();
        }
        // Type a character.
        KeyCode::Char(c) => {
            app.filter.push(c);
        }
        _ => {}
    }
    false
}

fn handle_confirm_delete(app: &mut App, key: KeyEvent) -> bool {
    match key.code {
        // Confirm.
        KeyCode::Enter | KeyCode::Char('y') | KeyCode::Char('Y') => {
            if let Some(ticket) = app.selected_ticket().cloned() {
                if std::fs::remove_file(&ticket.path).is_ok() {
                    let _ = app.db.delete_ticket(&ticket.id, &app.branch);
                    app.set_message(&format!("Deleted {}", ticket.id));
                    let _ = app.reload();
                } else {
                    app.set_message(&format!("Failed to delete {}", ticket.id));
                }
            }
            app.mode = Mode::Normal;
        }
        // Cancel.
        _ => {
            app.mode = Mode::Normal;
        }
    }
    false
}

fn handle_help(app: &mut App, key: KeyEvent) -> bool {
    match key.code {
        // Close help.
        KeyCode::Char('q') | KeyCode::Esc | KeyCode::Char('?') | KeyCode::Enter => {
            app.mode = Mode::Normal;
        }
        // Scroll help.
        KeyCode::Down => {
            app.help_scroll = app.help_scroll.saturating_add(1);
        }
        KeyCode::Up => {
            app.help_scroll = app.help_scroll.saturating_sub(1);
        }
        KeyCode::PageDown => {
            app.help_scroll = app.help_scroll.saturating_add(10);
        }
        KeyCode::PageUp => {
            app.help_scroll = app.help_scroll.saturating_sub(10);
        }
        _ => {}
    }
    false
}

fn handle_settings(app: &mut App, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Char('q') | KeyCode::Esc | KeyCode::Char('s') | KeyCode::Enter => {
            app.mode = Mode::Normal;
        }
        // Toggle theme with left/right or l/r
        KeyCode::Left | KeyCode::Right | KeyCode::Char('l') | KeyCode::Char('h') => {
            app.theme = match app.theme.name {
                ThemeName::Dark => Theme::light(),
                ThemeName::Light => Theme::dark(),
            };
            save_theme(&app.repo_root, &app.theme);
        }
        _ => {}
    }
    false
}

fn load_theme(repo_root: &std::path::Path) -> Theme {
    let path = repo_root.join(".ticketry").join("theme");
    match std::fs::read_to_string(&path) {
        Ok(s) if s.trim() == "light" => Theme::light(),
        _ => Theme::dark(),
    }
}

fn save_theme(repo_root: &std::path::Path, theme: &Theme) {
    let path = repo_root.join(".ticketry").join("theme");
    let contents = match theme.name {
        ThemeName::Dark => "dark\n",
        ThemeName::Light => "light\n",
    };
    let _ = std::fs::write(&path, contents);
}

fn run_app(terminal: &mut Terminal<impl ratatui::backend::Backend>, app: &mut App) -> Result<()> {
    // Spawn background watcher so the UI is immediately responsive.  If the
    // watcher or `git worktree list` hangs (e.g. credential helper), the TUI
    // stays alive and the user can still quit with q.
    let (fs_tx, fs_rx) = mpsc::channel::<notify::Result<FsEvent>>();
    let repo_root = app.repo_root.clone();
    let branch = app.branch.clone();
    let watcher_started = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let watcher_ok = watcher_started.clone();
    std::thread::spawn(move || {
        if let Ok(mut watcher) = recommended_watcher(fs_tx) {
            let _ = watcher.watch(&repo_root, RecursiveMode::Recursive);
            if let Ok(worktrees) = git::list_worktrees(&repo_root) {
                for (b, wt_root) in worktrees {
                    if b == branch {
                        continue;
                    }
                    let _ = watcher.watch(&wt_root, RecursiveMode::Recursive);
                }
            }
        }
        watcher_ok.store(true, std::sync::atomic::Ordering::Relaxed);
    });

    // Simple debounce state: only reload once per burst of FS events.
    let mut needs_reload = false;

    loop {
        terminal.draw(|f| ui(f, app))?;

        app.tick_message();

        // Drain any FS events the watcher collected.
        while let Ok(Ok(event)) = fs_rx.try_recv() {
            match event.kind {
                notify::EventKind::Create(_)
                | notify::EventKind::Modify(_)
                | notify::EventKind::Remove(_) => needs_reload = true,
                _ => {}
            }
            // Don't bother matching exact paths—just reindex everything when
            // anything changes. This is simpler and avoids keeping a separate
            // reference to (path, branch) pairs from the watcher thread.
            let _ = &event; // silence unused warning
        }
        if needs_reload && watcher_started.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = reindex_branch(&app.db, &app.repo_root, &app.branch);
            let _ = app.reload();
            needs_reload = false;
        }

        if event::poll(std::time::Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                if handle_input(app, key) {
                    return Ok(());
                }
            }
        }
    }
}

// ── Rendering ─────────────────────────────────────────────────────────────────

fn ui(f: &mut Frame, app: &App) {
    let main_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(f.size());

    // ── Panes ─────────────────────────────────────────────────────────────
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(35), Constraint::Percentage(65)])
        .split(main_chunks[0]);

    render_list(f, panes[0], app);
    render_detail(f, panes[1], app);
    render_footer(f, main_chunks[1], app);

    // ── Modal overlays ────────────────────────────────────────────────────
    if app.mode == Mode::ConfirmDelete {
        render_confirm_delete(f, app);
    }
    if app.mode == Mode::Help {
        render_help(f, app);
    }
    if app.mode == Mode::Settings {
        render_settings(f, app);
    }
}

// ── Left pane: ticket list ────────────────────────────────────────────────────

fn render_list(f: &mut Frame, area: Rect, app: &App) {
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
            let cycle_marker = if app.cycle_ids.contains(&t.id) {
                "⚠ "
            } else {
                ""
            };
            let divergent_marker = if app.divergent_ids.contains(&t.id) {
                "≠ "
            } else {
                ""
            };
            ListItem::new(Line::from(vec![
                Span::raw(indent),
                Span::raw(prefix),
                Span::styled(
                    format!("{:<20}", t.id),
                    Style::default()
                        .fg(app.theme.accent)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("[{:^11}]", t.status),
                    Style::default()
                        .fg(status_color)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(cycle_marker, Style::default().fg(Color::Red)),
                Span::styled(divergent_marker, Style::default().fg(Color::Magenta)),
                Span::styled(
                    format!(" {}", t.title),
                    Style::default().add_modifier(Modifier::ITALIC),
                ),
            ]))
        })
        .collect();

    let title = match app.mode {
        Mode::Filter => format!(" Filter: {}█ ", app.filter),
        _ if !app.filter.is_empty() => {
            format!(" {} — {} (filtered) ", app.branch, visible.len())
        }
        _ => format!(
            " {} — {}    http://localhost:{} ",
            app.branch,
            visible.len(),
            ticketry_web::PORT
        ),
    };

    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title))
        .highlight_style(
            Style::default()
                .bg(app.theme.selection_bg)
                .add_modifier(Modifier::BOLD),
        );

    let mut state = app.list_state.clone();
    f.render_stateful_widget(list, area, &mut state);
}

// ── Shared style presets ──────────────────────────────────────────────────────

const BOLD: Style = Style::new().add_modifier(Modifier::BOLD);
const ITALIC: Style = Style::new().add_modifier(Modifier::ITALIC);

// ── Lightweight Markdown → ratatui Lines ────────────────────────────────────

/// Parse a Markdown string into styled ratatui Lines.
fn markdown_to_lines(md: &str, theme: &Theme) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = Vec::new();

    for raw in md.lines() {
        let trimmed = raw.trim();

        // ── Blank line ────────────────────────────────────────────
        if trimmed.is_empty() {
            lines.push(Line::from(""));
            continue;
        }

        // ── Heading ───────────────────────────────────────────────
        if let Some(rest) = trimmed.strip_prefix("### ") {
            lines.push(Line::from(Span::styled(
                rest.to_string(),
                BOLD.add_modifier(Modifier::UNDERLINED).fg(theme.heading),
            )));
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("## ") {
            lines.push(Line::from(Span::styled(
                rest.to_string(),
                BOLD.fg(theme.heading),
            )));
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# ") {
            lines.push(Line::from(Span::styled(
                rest.to_string(),
                BOLD.add_modifier(Modifier::UNDERLINED).fg(theme.heading),
            )));
            continue;
        }

        // ── Horizontal rule ───────────────────────────────────────
        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            lines.push(Line::from(Span::styled(
                "─".repeat(40),
                Style::default().fg(theme.muted),
            )));
            continue;
        }

        // ── Blockquote ────────────────────────────────────────────
        if let Some(rest) = trimmed.strip_prefix("> ") {
            lines.push(Line::from(vec![
                Span::styled("│ ", Style::default().fg(theme.muted)),
                Span::styled(rest.to_string(), ITALIC.add_modifier(Modifier::DIM)),
            ]));
            continue;
        }

        // ── Unordered list ────────────────────────────────────────
        if let Some(rest) = trimmed.strip_prefix("- ") {
            lines.push(Line::from(inline_spans(&format!("  • {rest}"), theme)));
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("* ") {
            lines.push(Line::from(inline_spans(&format!("  • {rest}"), theme)));
            continue;
        }

        // ── Ordered list ──────────────────────────────────────────
        if let Some(rest) = strip_ordered_prefix(trimmed) {
            let prefix_end = trimmed.find(". ").unwrap() + 2;
            let num = &trimmed[..prefix_end];
            lines.push(Line::from(inline_spans(&format!("  {num}{rest}"), theme)));
            continue;
        }

        // ── Inline code block (backtick fence) — skip for now ─────
        if trimmed.starts_with("```") {
            lines.push(Line::from(Span::styled(
                "[code block]",
                Style::default().fg(theme.muted),
            )));
            continue;
        }

        // ── Plain paragraph ───────────────────────────────────────
        lines.push(Line::from(inline_spans(raw, theme)));
    }

    lines
}

/// Parse inline Markdown into styled Spans (bold, italic, code, links).
fn inline_spans(text: &str, theme: &Theme) -> Vec<Span<'static>> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut buf = String::new();

    while i < len {
        // ── ** bold ** ──────────────────────────────────────
        if i + 1 < len && chars[i] == '*' && chars[i + 1] == '*' {
            flush_buf(&mut spans, &mut buf);
            i += 2; // skip **
            let mut bold_text = String::new();
            while i + 1 < len && !(chars[i] == '*' && chars[i + 1] == '*') {
                bold_text.push(chars[i]);
                i += 1;
            }
            if i + 1 < len {
                i += 2; // skip closing **
            }
            if !bold_text.is_empty() {
                spans.push(Span::styled(bold_text, BOLD));
            }
            continue;
        }

        // ── __ bold __ ──────────────────────────────────────
        if i + 1 < len && chars[i] == '_' && chars[i + 1] == '_' {
            flush_buf(&mut spans, &mut buf);
            i += 2;
            let mut bold_text = String::new();
            while i + 1 < len && !(chars[i] == '_' && chars[i + 1] == '_') {
                bold_text.push(chars[i]);
                i += 1;
            }
            if i + 1 < len {
                i += 2;
            }
            if !bold_text.is_empty() {
                spans.push(Span::styled(bold_text, BOLD));
            }
            continue;
        }

        // ── * italic * ──────────────────────────────────────
        if chars[i] == '*' && (i + 1 >= len || chars[i + 1] != '*') {
            // Not **, so treat as italic delimiter
            flush_buf(&mut spans, &mut buf);
            i += 1; // skip *
            let mut it_text = String::new();
            while i < len && chars[i] != '*' {
                it_text.push(chars[i]);
                i += 1;
            }
            if i < len {
                i += 1; // skip closing *
            }
            if !it_text.is_empty() {
                spans.push(Span::styled(it_text, ITALIC));
            }
            continue;
        }

        // ── _ italic _ ──────────────────────────────────────
        if chars[i] == '_' && (i + 1 >= len || chars[i + 1] != '_') {
            flush_buf(&mut spans, &mut buf);
            i += 1;
            let mut it_text = String::new();
            while i < len && chars[i] != '_' {
                it_text.push(chars[i]);
                i += 1;
            }
            if i < len {
                i += 1;
            }
            if !it_text.is_empty() {
                spans.push(Span::styled(it_text, ITALIC));
            }
            continue;
        }

        // ── ` inline code ` ────────────────────────────────
        if chars[i] == '`' {
            flush_buf(&mut spans, &mut buf);
            i += 1;
            let mut code_text = String::new();
            while i < len && chars[i] != '`' {
                code_text.push(chars[i]);
                i += 1;
            }
            if i < len {
                i += 1; // skip closing `
            }
            if !code_text.is_empty() {
                spans.push(Span::styled(
                    code_text,
                    Style::default()
                        .fg(theme.code_fg)
                        .bg(theme.code_bg)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            continue;
        }

        // ── [ link ]( url ) ─────────────────────────────────
        if chars[i] == '[' {
            flush_buf(&mut spans, &mut buf);
            i += 1; // skip [
            let mut link_text = String::new();
            while i < len && chars[i] != ']' {
                link_text.push(chars[i]);
                i += 1;
            }
            i += 1; // skip ]
                    // Skip the (url) portion
            if i < len && chars[i] == '(' {
                i += 1;
                while i < len && chars[i] != ')' {
                    i += 1;
                }
                if i < len {
                    i += 1; // skip )
                }
            }
            if !link_text.is_empty() {
                spans.push(Span::styled(
                    link_text,
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::UNDERLINED),
                ));
            }
            continue;
        }

        buf.push(chars[i]);
        i += 1;
    }

    flush_buf(&mut spans, &mut buf);
    spans
}

fn flush_buf(spans: &mut Vec<Span<'static>>, buf: &mut String) {
    if !buf.is_empty() {
        spans.push(Span::raw(buf.clone()));
        buf.clear();
    }
}

/// Resolve `@path` transclusions then render the body as styled lines.
fn description_lines(
    description: &str,
    repo_root: &std::path::Path,
    theme: &Theme,
) -> Vec<Line<'static>> {
    let resolved = resolve_transclusions(description, repo_root);
    markdown_to_lines(&resolved, theme)
}

fn strip_ordered_prefix(s: &str) -> Option<&str> {
    let dot = s.find(". ")?;
    let num_part = &s[..dot];
    if num_part.chars().all(|c| c.is_ascii_digit()) {
        Some(&s[dot + 2..])
    } else {
        None
    }
}

// ── Right pane: ticket detail ─────────────────────────────────────────────────

fn render_detail(f: &mut Frame, area: Rect, app: &App) {
    let detail_lines = detail_lines(app);
    let line_count = detail_lines.len() as u16;

    let title = if let Some(t) = app.selected_ticket() {
        format!(" {} ", t.id)
    } else {
        " Detail ".to_string()
    };

    let detail = Paragraph::new(detail_lines)
        .block(Block::default().borders(Borders::ALL).title(title))
        .wrap(Wrap { trim: false })
        .scroll((app.detail_scroll, 0));

    f.render_widget(detail, area);

    // Scroll indicator
    let inner_height = area.height.saturating_sub(2); // minus borders
    if line_count > inner_height && inner_height > 0 {
        let max_scroll = line_count.saturating_sub(inner_height);
        let pct = if max_scroll == 0 {
            0
        } else {
            (app.detail_scroll as u64 * 100 / max_scroll as u64).min(100)
        };
        let indicator = format!(" {pct}% ");
        let ilen = indicator.len() as u16;
        let x = area.x + area.width.saturating_sub(ilen + 1);
        let y = area.y + area.height.saturating_sub(1);
        f.render_widget(
            Paragraph::new(Span::styled(
                indicator,
                Style::default().bg(Color::DarkGray).fg(Color::Gray),
            )),
            Rect::new(x, y, ilen, 1),
        );
    }
}

fn detail_lines(app: &App) -> Vec<Line<'_>> {
    let Some(t) = app.selected_ticket() else {
        return vec![Line::from("No ticket selected.")];
    };

    // ── Header: ID (bold cyan) + title ───────────────────────────────
    let t_theme = &app.theme;
    let mut lines = vec![
        Line::from(vec![
            Span::styled(t.id.clone(), BOLD.fg(t_theme.accent)),
            Span::styled(format!("  {}", t.title), ITALIC),
        ]),
        Line::from(""),
    ];

    // ── Metadata fields (labels dim+italic, values normal or bold) ───
    let label_style = Style::default()
        .fg(t_theme.text_dim)
        .add_modifier(Modifier::ITALIC);
    let status_color = match t.status.as_str() {
        "done" => Color::Green,
        "in-progress" => Color::Yellow,
        "blocked" => Color::Red,
        "draft" => Color::DarkGray,
        _ => Color::Gray,
    };
    lines.push(Line::from(vec![
        Span::styled("Status:    ", label_style),
        Span::styled(&t.status, BOLD.fg(status_color)),
    ]));

    lines.push(Line::from(vec![
        Span::styled("File:      ", label_style),
        Span::styled(
            t.path.display().to_string(),
            Style::default().fg(t_theme.text_dim),
        ),
    ]));

    if let Some(ref a) = t.assignee {
        lines.push(Line::from(vec![
            Span::styled("Assignee:  ", label_style),
            Span::raw(a.clone()),
        ]));
    }
    if let Some(ref p) = t.priority {
        lines.push(Line::from(vec![
            Span::styled("Priority:  ", label_style),
            Span::raw(p.to_string()),
        ]));
    }
    if !t.labels.is_empty() {
        lines.push(Line::from(vec![
            Span::styled("Labels:    ", label_style),
            Span::raw(t.labels.join(", ")),
        ]));
    }
    if !t.milestones.is_empty() {
        lines.push(Line::from(vec![
            Span::styled("Milestones: ", label_style),
            Span::raw(t.milestones.join(", ")),
        ]));
    }
    if !t.depends_on.is_empty() {
        lines.push(Line::from(vec![
            Span::styled("Depends on: ", label_style),
            Span::raw(t.depends_on.join(", ")),
        ]));
    }

    // ── Cycle warning ───────────────────────────────────────────────
    if app.cycle_ids.contains(&t.id) {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![Span::styled(
            "⚠ Circular dependency detected",
            BOLD.fg(Color::Red),
        )]));
    }

    // ── Divergent branch states ──────────────────────────────────────
    if let Some(states) = app.branch_states.get(&t.id) {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![Span::styled(
            "Branch States",
            Style::default()
                .fg(t_theme.text_dim)
                .add_modifier(Modifier::UNDERLINED)
                .add_modifier(Modifier::BOLD),
        )]));
        for (b, s) in states {
            let is_current = b == &app.branch;
            let label = if is_current {
                format!("  {b}: {s}  ◀ current")
            } else {
                format!("  {b}: {s}")
            };
            lines.push(Line::from(vec![Span::styled(
                label,
                Style::default().fg(Color::Magenta),
            )]));
        }
    }

    // ── Description ─────────────────────────────────────────────────
    if !t.description.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![Span::styled(
            "Description",
            Style::default()
                .fg(t_theme.text_dim)
                .add_modifier(Modifier::UNDERLINED)
                .add_modifier(Modifier::BOLD),
        )]));
        lines.extend(description_lines(
            &t.description,
            &app.repo_root,
            &app.theme,
        ));
    }

    // ── Status message ──────────────────────────────────────────────
    if !app.message.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            app.message.clone(),
            BOLD.fg(Color::Green),
        )));
    }

    lines
}

// ── Footer ────────────────────────────────────────────────────────────────────

fn render_footer(f: &mut Frame, area: Rect, app: &App) {
    let line = match app.mode {
        Mode::Normal => footer_normal(app),
        Mode::Filter => Line::from(Span::styled(
            format!(
                " FILTER: type to filter, Enter to apply, Esc to cancel  ▏{}█ ",
                app.filter
            ),
            Style::default().bg(Color::Yellow).fg(Color::Black),
        )),
        Mode::ConfirmDelete => Line::from(Span::styled(
            " DELETE: press y to confirm, any other key to cancel ",
            Style::default().bg(Color::Red).fg(Color::White),
        )),
        Mode::Help => Line::from(Span::styled(
            " HELP: j/k ↑↓ scroll  q/Esc/Enter close ",
            Style::default().bg(Color::Blue).fg(Color::White),
        )),
        Mode::Settings => Line::from(Span::styled(
            " SETTINGS: ←↑→↓ to choose  Esc/Enter to close ",
            Style::default().bg(app.theme.accent).fg(Color::Black),
        )),
    };

    let footer = Paragraph::new(line).style(
        Style::default()
            .bg(app.theme.footer_bg)
            .fg(app.theme.footer_fg),
    );
    f.render_widget(footer, area);
}

fn footer_normal(app: &App) -> Line<'static> {
    let mut parts: Vec<Span> = Vec::new();

    let dim = Style::default()
        .fg(app.theme.text_dim)
        .add_modifier(Modifier::ITALIC);
    let bright = Style::default()
        .fg(app.theme.text)
        .add_modifier(Modifier::BOLD);

    parts.push(Span::styled(" ", dim));
    parts.push(Span::styled("↑↓", bright));
    parts.push(Span::styled(" nav  ", dim));
    parts.push(Span::styled("Home/End", bright));
    parts.push(Span::styled(" top/bot  ", dim));
    parts.push(Span::styled("/", bright));
    parts.push(Span::styled(" filter  ", dim));
    parts.push(Span::styled("m", bright));
    parts.push(Span::styled(" move  ", dim));
    parts.push(Span::styled("Del", bright));
    parts.push(Span::styled(" delete  ", dim));
    parts.push(Span::styled("?", bright));
    parts.push(Span::styled(" help  ", dim));
    parts.push(Span::styled("s", bright));
    parts.push(Span::styled(" settings  ", dim));
    parts.push(Span::styled("q", bright));
    parts.push(Span::styled(" quit ", dim));

    let selected = app.selected_ticket();
    if let Some(t) = selected {
        if let Some(next_status) = app.move_status(t) {
            parts.push(Span::styled("│ ", dim));
            parts.push(Span::styled(format!("m → {next_status}"), dim));
        }
    }

    Line::from(parts)
}

// ── Settings modal ──────────────────────────────────────────────────────

fn render_settings(f: &mut Frame, app: &App) {
    let current = app.theme.name.label();
    let other = app.theme.name.next().label();

    let theme = &app.theme;
    let text = vec![
        Line::from(""),
        Line::from(Span::styled(
            " Settings ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD)
                .add_modifier(Modifier::UNDERLINED),
        )),
        Line::from(""),
        Line::from(Span::raw(format!(
            "  Theme: {current}  ←→  Switch to {other}"
        ))),
        Line::from(""),
        Line::from(""),
        Line::from(Span::styled(
            "  ← → / h l   toggle theme",
            Style::default().add_modifier(Modifier::DIM),
        )),
        Line::from(Span::styled(
            "  Esc / Enter / s   close",
            Style::default().add_modifier(Modifier::DIM),
        )),
    ];

    let popup = Paragraph::new(text)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .style(Style::default().bg(theme.surface).fg(theme.text)),
        )
        .style(Style::default().fg(theme.text));

    let area = centered_rect(50, 14, f.size());
    f.render_widget(Clear, area);
    f.render_widget(popup, area);
}

fn render_confirm_delete(f: &mut Frame, app: &App) {
    let ticket = app
        .selected_ticket()
        .map(|t| format!("{} — {}", t.id, t.title))
        .unwrap_or_else(|| "unknown".to_string());

    let text = vec![
        Line::from(""),
        Line::from(Span::styled(
            " Confirm Delete ",
            Style::default()
                .fg(Color::Red)
                .add_modifier(Modifier::BOLD)
                .add_modifier(Modifier::UNDERLINED),
        )),
        Line::from(""),
        Line::from(Span::styled(
            format!("  {ticket}"),
            Style::default().add_modifier(Modifier::ITALIC),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "  [y / Enter] confirm    [any other key] cancel",
            Style::default().add_modifier(Modifier::DIM),
        )),
    ];

    let popup = Paragraph::new(text)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .style(Style::default().bg(app.theme.surface).fg(app.theme.text)),
        )
        .style(Style::default().fg(app.theme.text));

    let area = centered_rect(50, 8, f.size());
    f.render_widget(Clear, area);
    f.render_widget(popup, area);
}

// ── Help modal ────────────────────────────────────────────────────────────────

fn render_help(f: &mut Frame, app: &App) {
    let help_text = vec![
        Line::from(Span::styled(
            " KEYBOARD SHORTCUTS ",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
                .add_modifier(Modifier::UNDERLINED),
        )),
        Line::from(""),
        Line::from(Span::styled(
            " Navigation",
            Style::default()
                .add_modifier(Modifier::UNDERLINED)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from("    ↑↓ / j k        move up / down"),
        Line::from("    ←→              scroll detail pane"),
        Line::from("    Home / End      go to top / bottom"),
        Line::from("    PgUp / PgDn     page up / down"),
        Line::from("    Ctrl+↑↓         scroll detail by page"),
        Line::from(""),
        Line::from(Span::styled(
            " Actions",
            Style::default()
                .add_modifier(Modifier::UNDERLINED)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from("    Enter           confirm / apply filter"),
        Line::from("    m               move ticket (cycle status)"),
        Line::from("    Delete / d      delete ticket (asks to confirm)"),
        Line::from("    Backspace / Esc clear filter"),
        Line::from(""),
        Line::from(Span::styled(
            " Filter & Help",
            Style::default()
                .add_modifier(Modifier::UNDERLINED)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from("    /               filter by id, title, or status"),
        Line::from("    Enter           apply filter"),
        Line::from("    Esc             cancel filter"),
        Line::from("    ?               this help screen"),
        Line::from(""),
        Line::from(Span::styled(
            " Quit",
            Style::default()
                .add_modifier(Modifier::UNDERLINED)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from("    q               quit"),
    ];

    let popup = Paragraph::new(help_text)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Help ")
                .style(Style::default().bg(app.theme.surface).fg(app.theme.text)),
        )
        .style(Style::default().fg(app.theme.text))
        .scroll((app.help_scroll, 0));

    let area = centered_rect(50, 70, f.size());
    f.render_widget(Clear, area);
    f.render_widget(popup, area);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

// ── Entry point ───────────────────────────────────────────────────────────────

pub fn run() -> Result<()> {
    use std::io::IsTerminal;
    if !std::io::stdout().is_terminal() {
        anyhow::bail!("stdout is not a terminal — `ticketry ui` requires a real TTY");
    }

    // Install a panic hook to restore the terminal if the TUI crashes.
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(std::io::stderr(), LeaveAlternateScreen);
        let _ = execute!(std::io::stderr(), cursor::Show);
        original_hook(info);
    }));

    let mut app = App::open()?;

    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = ratatui::backend::CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let result = run_app(&mut terminal, &mut app);

    let _ = disable_raw_mode();
    let _ = execute!(terminal.backend_mut(), LeaveAlternateScreen);
    let _ = terminal.show_cursor();

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_markdown_parser() {
        let input = "\
# Big Heading

This has **bold** and *italic* and `code` inline.

## Subheading

- list item with **bold**
- another with *italic*

> blockquote text

---

[link text](https://example.com)";

        let lines = markdown_to_lines(input, &Theme::dark());

        // Heading
        assert!(lines[0].to_string().contains("Big Heading"));

        // Bold
        assert!(lines[2].to_string().contains("bold"));

        // List items
        let list1 = lines[6].to_string();
        assert!(list1.contains("•"), "expected bullet: {list1}");

        // Blockquote
        let bq = lines[9].to_string();
        assert!(bq.contains("│"), "expected blockquote bar: {bq}");

        // Horizontal rule
        assert!(lines[11].to_string().contains("─"));

        // Link
        assert!(lines[13].to_string().contains("link text"));
    }

    #[test]
    fn description_lines_resolve_includes() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let snippet = root.join("snippet.md");
        std::fs::write(&snippet, "Included **bold** text.\n").unwrap();

        let body = "See below:\n\n@snippet.md\n";
        let lines = description_lines(body, root, &Theme::dark());
        let rendered = lines
            .iter()
            .map(|l| l.to_string())
            .collect::<Vec<_>>()
            .join("\n");

        assert!(rendered.contains("See below"));
        assert!(
            rendered.contains("bold"),
            "expected included content: {rendered}"
        );
        assert!(!rendered.contains("@snippet.md"));
    }

    #[test]
    fn description_lines_missing_include_shows_marker() {
        let tmp = tempfile::tempdir().unwrap();
        let body = "@no-such-file.md\n";
        let lines = description_lines(body, tmp.path(), &Theme::dark());
        let rendered = lines
            .iter()
            .map(|l| l.to_string())
            .collect::<Vec<_>>()
            .join("\n");

        // Brackets are stripped by the inline link parser; the marker text remains visible.
        assert!(rendered.contains("missing include: no-such-file.md"));
        assert!(!rendered.contains("@no-such-file.md"));
    }
}
