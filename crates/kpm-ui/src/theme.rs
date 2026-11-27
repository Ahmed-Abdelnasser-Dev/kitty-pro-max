use ratatui::style::{Color, Modifier, Style};

/// Restrained monochrome palette inheriting the host Kitty terminal background/foreground.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub use_color: bool,
}

impl Theme {
    /// Resolves color usage from `NO_COLOR` (non-empty `NO_COLOR` disables ANSI hue).
    #[must_use]
    pub fn from_env() -> Self {
        let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        Self {
            use_color: !no_color,
        }
    }

    /// Explicit constructor for tests.
    #[must_use]
    pub const fn default_with_color(use_color: bool) -> Self {
        Self { use_color }
    }

    /// Monochrome fallback with zero color overrides.
    #[must_use]
    pub const fn no_color() -> Self {
        Self { use_color: false }
    }

    #[must_use]
    pub fn surface_style(self) -> Style {
        Style::default().bg(Color::Reset).fg(Color::Reset)
    }

    #[must_use]
    pub fn header_style(self) -> Style {
        Style::default()
            .bg(Color::Reset)
            .fg(Color::Reset)
            .add_modifier(Modifier::BOLD)
    }

    #[must_use]
    pub fn muted_style(self) -> Style {
        if self.use_color {
            Style::default().bg(Color::Reset).fg(Color::DarkGray)
        } else {
            Style::default()
                .bg(Color::Reset)
                .fg(Color::Reset)
                .add_modifier(Modifier::DIM)
        }
    }

    #[must_use]
    pub fn active_marker_style(self) -> Style {
        if self.use_color {
            Style::default()
                .bg(Color::Reset)
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .bg(Color::Reset)
                .fg(Color::Reset)
                .add_modifier(Modifier::BOLD)
        }
    }

    #[must_use]
    pub fn selected_row_style(self) -> Style {
        if self.use_color {
            Style::default()
                .bg(Color::Reset)
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .bg(Color::Reset)
                .fg(Color::Reset)
                .add_modifier(Modifier::REVERSED)
        }
    }

    #[must_use]
    pub fn plus_accent_style(self) -> Style {
        if self.use_color {
            Style::default()
                .bg(Color::Reset)
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .bg(Color::Reset)
                .fg(Color::Reset)
                .add_modifier(Modifier::BOLD)
        }
    }

    #[must_use]
    pub fn focus_field_style(self) -> Style {
        if self.use_color {
            Style::default()
                .bg(Color::Reset)
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .bg(Color::Reset)
                .fg(Color::Reset)
                .add_modifier(Modifier::UNDERLINED | Modifier::BOLD)
        }
    }

    #[must_use]
    pub fn error_style(self) -> Style {
        if self.use_color {
            Style::default()
                .bg(Color::Reset)
                .fg(Color::Red)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .bg(Color::Reset)
                .fg(Color::Reset)
                .add_modifier(Modifier::BOLD)
        }
    }

    fn semantic_style(self, fg: Color, color_mod: Modifier, mono_mod: Modifier) -> Style {
        if self.use_color {
            Style::default()
                .bg(Color::Reset)
                .fg(fg)
                .add_modifier(color_mod)
        } else {
            Style::default()
                .bg(Color::Reset)
                .fg(Color::Reset)
                .add_modifier(mono_mod)
        }
    }

    #[must_use]
    pub fn warning_style(self) -> Style {
        self.semantic_style(Color::Yellow, Modifier::BOLD, Modifier::BOLD)
    }

    #[must_use]
    pub fn critical_style(self) -> Style {
        self.semantic_style(
            Color::Red,
            Modifier::BOLD,
            Modifier::BOLD | Modifier::REVERSED,
        )
    }

    #[must_use]
    pub fn ok_accent_style(self) -> Style {
        self.semantic_style(Color::Green, Modifier::BOLD, Modifier::BOLD)
    }
}
