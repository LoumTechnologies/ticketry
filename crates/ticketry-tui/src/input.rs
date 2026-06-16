use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ticketry_core::parser;

use crate::app::{App, Mode};
use crate::theme::{save_theme, Theme, ThemeName};

pub(crate) fn handle_input(app: &mut App, key: KeyEvent) -> bool {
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
