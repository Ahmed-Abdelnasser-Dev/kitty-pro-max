use kpm_core::PaneRole;
use ratatui::style::{Color, Modifier, Style};

/// Restrained monochrome palette inheriting the host Kitty terminal background/foreground.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub use_color: bool,
    pub use_ascii: bool,
}

impl Theme {
    /// Resolves color and ASCII icon usage from `NO_COLOR` and `KPM_ASCII` / `TONY_ASCII`.
    #[must_use]
    pub fn from_env() -> Self {
        let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        let ascii_env = ["KPM_ASCII", "TONY_ASCII"].into_iter().any(|key| {
            std::env::var(key).is_ok_and(|val| {
                let norm = val.trim().to_ascii_lowercase();
                !norm.is_empty() && norm != "0" && norm != "false" && norm != "no"
            })
        });
        Self {
            use_color: !no_color,
            use_ascii: ascii_env,
        }
    }

    /// Explicit constructor for tests.
    #[must_use]
    pub const fn default_with_color(use_color: bool) -> Self {
        Self {
            use_color,
            use_ascii: false,
        }
    }

    /// Monochrome fallback with zero color overrides.
    #[must_use]
    pub const fn no_color() -> Self {
        Self {
            use_color: false,
            use_ascii: false,
        }
    }

    /// Returns a copy of this theme with ASCII icon fallback enabled or disabled.
    #[must_use]
    pub const fn with_ascii(mut self, use_ascii: bool) -> Self {
        self.use_ascii = use_ascii;
        self
    }

    /// Returns the single-cell icon glyph for a `PaneRole` (Unicode with ASCII fallback).
    #[must_use]
    pub const fn pane_role_icon(self, role: &PaneRole) -> &'static str {
        if self.use_ascii {
            match role {
                PaneRole::Shell => ">",
                PaneRole::Claude => "C",
                PaneRole::Gemini => "G",
                PaneRole::Codex => "X",
                PaneRole::Browser => "B",
                PaneRole::Editor => "E",
                PaneRole::Resources => "R",
                PaneRole::Chrome => "#",
                PaneRole::Custom(_) => "*",
            }
        } else {
            match role {
                PaneRole::Shell => "❯",
                PaneRole::Claude => "✦",
                PaneRole::Gemini => "✧",
                PaneRole::Codex => "◈",
                PaneRole::Browser => "◎",
                PaneRole::Editor => "✎",
                PaneRole::Resources => "▤",
                PaneRole::Chrome => "▪",
                PaneRole::Custom(_) => "•",
            }
        }
    }

    /// Returns the semantic color style for a `PaneRole` icon.
    #[must_use]
    pub fn pane_role_style(self, role: &PaneRole) -> Style {
        if !self.use_color {
            return Style::default().bg(Color::Reset).fg(Color::Reset);
        }
        let fg = match role {
            PaneRole::Shell => Color::Green,
            PaneRole::Claude => Color::Yellow,
            PaneRole::Gemini => Color::Blue,
            PaneRole::Codex => Color::Magenta,
            PaneRole::Browser => Color::Cyan,
            PaneRole::Editor => Color::LightBlue,
            PaneRole::Resources => Color::LightYellow,
            PaneRole::Chrome | PaneRole::Custom(_) => Color::Gray,
        };
        Style::default().bg(Color::Reset).fg(fg)
    }

    #[must_use]
    pub const fn active_workspace_marker(self) -> &'static str {
        if self.use_ascii { "v" } else { "▾" }
    }

    #[must_use]
    pub const fn inactive_workspace_marker(self) -> &'static str {
        if self.use_ascii { "." } else { "·" }
    }

    #[must_use]
    pub const fn focused_pane_marker(self) -> &'static str {
        if self.use_ascii { ">" } else { "▸" }
    }

    #[must_use]
    pub const fn active_child_badge(self) -> &'static str {
        if self.use_ascii { "*" } else { "•" }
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
