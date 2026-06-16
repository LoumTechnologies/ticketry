use anyhow::Result;
use crossterm::event::{self, Event};
use notify::{recommended_watcher, Event as FsEvent, RecursiveMode, Watcher};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap},
    Frame, Terminal,
};
use std::sync::mpsc;
use ticketry_core::{git, reindex_branch};

use crate::app::{App, Mode};
use crate::input::handle_input;
use crate::markdown::description_lines;
const BOLD: Style = Style::new().add_modifier(Modifier::BOLD);
const ITALIC: Style = Style::new().add_modifier(Modifier::ITALIC);

pub(crate) fn run_app(
    terminal: &mut Terminal<impl ratatui::backend::Backend>,
    app: &mut App,
) -> Result<()> {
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
