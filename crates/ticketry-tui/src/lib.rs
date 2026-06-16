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
mod app;
mod input;
mod markdown;
mod render;
mod theme;

#[cfg(test)]
mod tests;

use anyhow::Result;
use crossterm::{
    cursor,
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::Terminal;

use crate::app::App;
use crate::render::run_app;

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
