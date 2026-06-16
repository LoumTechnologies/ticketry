use ratatui::style::Color;

// ── Theme ─────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThemeName {
    Dark,
    Light,
}

impl ThemeName {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
    pub(crate) fn label(self) -> &'static str {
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
pub(crate) struct Theme {
    pub(crate) name: ThemeName,
    pub(crate) text: Color,
    pub(crate) text_dim: Color,
    pub(crate) accent: Color,
    pub(crate) accent_dim: Color,
    pub(crate) code_bg: Color,
    pub(crate) code_fg: Color,
    pub(crate) surface: Color,
    pub(crate) surface_border: Color,
    pub(crate) selection_bg: Color,
    pub(crate) footer_bg: Color,
    pub(crate) footer_fg: Color,
    pub(crate) heading: Color,
    pub(crate) muted: Color,
}

impl Theme {
    pub(crate) fn dark() -> Self {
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

    pub(crate) fn light() -> Self {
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

pub(crate) fn load_theme(repo_root: &std::path::Path) -> Theme {
    let path = repo_root.join(".ticketry").join("theme");
    match std::fs::read_to_string(&path) {
        Ok(s) if s.trim() == "light" => Theme::light(),
        _ => Theme::dark(),
    }
}

pub(crate) fn save_theme(repo_root: &std::path::Path, theme: &Theme) {
    let path = repo_root.join(".ticketry").join("theme");
    let contents = match theme.name {
        ThemeName::Dark => "dark\n",
        ThemeName::Light => "light\n",
    };
    let _ = std::fs::write(&path, contents);
}
