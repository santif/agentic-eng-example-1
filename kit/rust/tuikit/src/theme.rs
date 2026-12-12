use ratatui::style::{Color, Modifier, Style};

/// Domain-neutral visual theme identifiers mirroring multi-design-system ergonomics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeId {
    /// Warm, spacious editorial hierarchy.
    Atelier,
    /// High-density, precision tabular layout.
    Ledger,
    /// High-contrast operational layout for rapid scanning.
    Tactile,
}

impl ThemeId {
    pub const ALL: [ThemeId; 3] = [ThemeId::Atelier, ThemeId::Ledger, ThemeId::Tactile];

    pub fn as_str(self) -> &'static str {
        match self {
            ThemeId::Atelier => "atelier",
            ThemeId::Ledger => "ledger",
            ThemeId::Tactile => "tactile",
        }
    }
}

/// Terminal color capability mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    Color,
    NoColor,
}

/// Semantic terminal theme token set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub id: ThemeId,
    pub mode: ColorMode,
    pub primary: Color,
    pub accent: Color,
    pub muted: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub border: Color,
    pub border_focus: Color,
    pub selection_bg: Color,
    pub selection_fg: Color,
}

impl Theme {
    /// Builds a theme for `id`, automatically honoring the `NO_COLOR` environment variable.
    pub fn for_env(id: ThemeId) -> Self {
        let mode = if std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
            ColorMode::NoColor
        } else {
            ColorMode::Color
        };
        Self::new(id, mode)
    }

    pub fn new(id: ThemeId, mode: ColorMode) -> Self {
        if mode == ColorMode::NoColor {
            return Self {
                id,
                mode,
                primary: Color::Reset,
                accent: Color::Reset,
                muted: Color::Reset,
                success: Color::Reset,
                warning: Color::Reset,
                danger: Color::Reset,
                border: Color::Reset,
                border_focus: Color::Reset,
                selection_bg: Color::Reset,
                selection_fg: Color::Reset,
            };
        }

        match id {
            ThemeId::Atelier => Self {
                id,
                mode,
                primary: Color::Rgb(46, 125, 91),
                accent: Color::Rgb(199, 125, 48),
                muted: Color::DarkGray,
                success: Color::Green,
                warning: Color::Yellow,
                danger: Color::LightRed,
                border: Color::Gray,
                border_focus: Color::Rgb(46, 125, 91),
                selection_bg: Color::Rgb(46, 125, 91),
                selection_fg: Color::White,
            },
            ThemeId::Ledger => Self {
                id,
                mode,
                primary: Color::Cyan,
                accent: Color::LightBlue,
                muted: Color::DarkGray,
                success: Color::Green,
                warning: Color::Yellow,
                danger: Color::Red,
                border: Color::DarkGray,
                border_focus: Color::Cyan,
                selection_bg: Color::Blue,
                selection_fg: Color::White,
            },
            ThemeId::Tactile => Self {
                id,
                mode,
                primary: Color::LightYellow,
                accent: Color::LightCyan,
                muted: Color::Gray,
                success: Color::LightGreen,
                warning: Color::LightYellow,
                danger: Color::LightRed,
                border: Color::White,
                border_focus: Color::LightYellow,
                selection_bg: Color::LightYellow,
                selection_fg: Color::Black,
            },
        }
    }

    pub fn header_style(&self) -> Style {
        if self.mode == ColorMode::NoColor {
            Style::default().add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else {
            Style::default()
                .fg(self.primary)
                .add_modifier(Modifier::BOLD)
        }
    }

    pub fn border_style(&self, focused: bool) -> Style {
        if self.mode == ColorMode::NoColor {
            if focused {
                Style::default().add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            }
        } else if focused {
            Style::default()
                .fg(self.border_focus)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(self.border)
        }
    }

    pub fn selected_style(&self) -> Style {
        if self.mode == ColorMode::NoColor {
            Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
        } else {
            Style::default()
                .bg(self.selection_bg)
                .fg(self.selection_fg)
                .add_modifier(Modifier::BOLD)
        }
    }

    pub fn muted_style(&self) -> Style {
        if self.mode == ColorMode::NoColor {
            Style::default().add_modifier(Modifier::DIM)
        } else {
            Style::default().fg(self.muted)
        }
    }

    pub fn accent_style(&self) -> Style {
        Style::default()
            .fg(self.accent)
            .add_modifier(Modifier::BOLD)
    }

    pub fn success_style(&self) -> Style {
        Style::default()
            .fg(self.success)
            .add_modifier(Modifier::BOLD)
    }

    pub fn warning_style(&self) -> Style {
        Style::default()
            .fg(self.warning)
            .add_modifier(Modifier::BOLD)
    }

    pub fn danger_style(&self) -> Style {
        Style::default()
            .fg(self.danger)
            .add_modifier(Modifier::BOLD)
    }
}
