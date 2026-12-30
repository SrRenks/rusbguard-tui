//! Terminal-native semantic styling and color capability handling.
//!
//! The default theme uses the terminal's own foreground/background, ANSI named
//! colors for semantic roles, and reverse/bold modifiers for selection and
//! focus. It never hardcodes RGB values and never relies on color alone.

use std::io::IsTerminal;

use ratatui::style::{Color, Modifier, Style};

use crate::domain::device::AuthorizationTarget;
use crate::domain::placement::PlacementExposure;
use crate::domain::rule_syntax::PolicyTarget;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    None,
    Ansi16,
    Ansi256,
    TrueColor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorPolicy {
    #[default]
    Auto,
    Never,
    Always,
    Ansi16,
    Ansi256,
    TrueColor,
}

impl ColorPolicy {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "never" | "none" | "no" => Ok(Self::Never),
            "always" | "yes" => Ok(Self::Always),
            "16" | "ansi16" | "ansi-16" => Ok(Self::Ansi16),
            "256" | "ansi256" | "ansi-256" => Ok(Self::Ansi256),
            "truecolor" | "true-color" | "24bit" | "24-bit" => Ok(Self::TrueColor),
            other => Err(format!(
                "invalid color mode '{other}'; use auto, never, always, 16, 256 or truecolor"
            )),
        }
    }

    pub fn from_env() -> Result<Self, String> {
        match std::env::var("RUSBGUARD_TUI_COLOR") {
            Ok(value) if !value.trim().is_empty() => Self::parse(&value),
            _ => Ok(Self::Auto),
        }
    }

    pub fn resolve(self) -> ColorMode {
        detect_mode_from(
            self,
            &|name| std::env::var(name).ok(),
            std::io::stdout().is_terminal(),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    mode: ColorMode,
}

impl Default for Theme {
    fn default() -> Self {
        Self::from_env_mode()
    }
}

impl Theme {
    pub const fn from_mode(mode: ColorMode) -> Self {
        Self { mode }
    }

    pub fn from_env() -> Self {
        let policy = ColorPolicy::from_env().unwrap_or_default();
        Self::from_mode(policy.resolve())
    }

    pub fn from_env_mode() -> Self {
        Self::from_env()
    }

    pub const fn mode(self) -> ColorMode {
        self.mode
    }

    pub const fn color_enabled(self) -> bool {
        !matches!(self.mode, ColorMode::None)
    }

    pub const fn base(self) -> Style {
        Style::new()
    }

    pub const fn muted(self) -> Style {
        Style::new().add_modifier(Modifier::DIM)
    }

    pub const fn heading(self) -> Style {
        self.strong_semantic(Color::Cyan)
    }

    pub const fn field_label(self) -> Style {
        self.label()
    }

    pub const fn label(self) -> Style {
        match self.mode {
            ColorMode::None => Style::new().add_modifier(Modifier::DIM),
            ColorMode::Ansi16 | ColorMode::Ansi256 | ColorMode::TrueColor => {
                Style::new().fg(Color::Cyan)
            }
        }
    }

    pub const fn section(self) -> Style {
        self.strong_semantic(Color::Cyan)
    }

    pub fn selection(self) -> Style {
        Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD)
    }

    pub fn focus(self) -> Style {
        self.selection()
    }

    pub const fn accent(self) -> Style {
        self.semantic(Color::Cyan)
    }

    pub const fn success(self) -> Style {
        self.semantic(Color::Green)
    }

    pub const fn warning(self) -> Style {
        self.semantic(Color::Yellow)
    }

    pub const fn danger(self) -> Style {
        self.semantic(Color::Red)
    }

    pub const fn target(self, target: Option<AuthorizationTarget>) -> Style {
        match target {
            Some(AuthorizationTarget::Allow) => self.success(),
            Some(AuthorizationTarget::Block) => self.danger(),
            Some(AuthorizationTarget::Reject) => self.danger(),
            None => self.warning(),
        }
    }

    pub const fn policy_target(self, target: Option<PolicyTarget>) -> Style {
        match target {
            Some(PolicyTarget::Allow) => self.success(),
            Some(PolicyTarget::Block | PolicyTarget::Reject) => self.danger(),
            Some(PolicyTarget::Match | PolicyTarget::Device) => self.accent(),
            None => self.warning(),
        }
    }

    pub const fn freshness(self, fresh: bool) -> Style {
        if fresh {
            self.success()
        } else {
            self.warning()
        }
    }

    pub const fn placement(self, exposure: PlacementExposure) -> Style {
        match exposure {
            PlacementExposure::External => self.strong_semantic(Color::Green),
            PlacementExposure::Internal => self.strong_semantic(Color::Magenta),
            PlacementExposure::RootHub => self.muted(),
            PlacementExposure::Unknown => self.strong_semantic(Color::Yellow),
        }
    }

    pub const fn help_section(self) -> Style {
        self.section()
    }

    pub const fn help_key(self) -> Style {
        self.strong_semantic(Color::Yellow)
    }

    const fn strong_semantic(self, color: Color) -> Style {
        match self.mode {
            ColorMode::None => Style::new().add_modifier(Modifier::BOLD),
            ColorMode::Ansi16 | ColorMode::Ansi256 | ColorMode::TrueColor => {
                Style::new().fg(color).add_modifier(Modifier::BOLD)
            }
        }
    }

    const fn semantic(self, color: Color) -> Style {
        match self.mode {
            ColorMode::None => Style::new().add_modifier(Modifier::BOLD),
            ColorMode::Ansi16 | ColorMode::Ansi256 | ColorMode::TrueColor => Style::new().fg(color),
        }
    }
}

pub fn detect_mode_from(
    policy: ColorPolicy,
    var: &dyn Fn(&str) -> Option<String>,
    is_tty: bool,
) -> ColorMode {
    match policy {
        ColorPolicy::Never => ColorMode::None,
        ColorPolicy::Ansi16 => ColorMode::Ansi16,
        ColorPolicy::Ansi256 => ColorMode::Ansi256,
        ColorPolicy::TrueColor => ColorMode::TrueColor,
        ColorPolicy::Always => detected_depth(var),
        ColorPolicy::Auto => {
            if no_color(var) || !is_tty || term_is_dumb(var) {
                ColorMode::None
            } else {
                detected_depth(var)
            }
        }
    }
}

fn no_color(var: &dyn Fn(&str) -> Option<String>) -> bool {
    var("NO_COLOR").is_some_and(|value| !value.is_empty())
}

fn term_is_dumb(var: &dyn Fn(&str) -> Option<String>) -> bool {
    let term = var("TERM").unwrap_or_default();
    term.trim().is_empty() || term.trim().eq_ignore_ascii_case("dumb")
}

fn detected_depth(var: &dyn Fn(&str) -> Option<String>) -> ColorMode {
    let colorterm = var("COLORTERM").unwrap_or_default().to_ascii_lowercase();
    if colorterm == "truecolor" || colorterm == "24bit" {
        return ColorMode::TrueColor;
    }
    let term = var("TERM").unwrap_or_default().to_ascii_lowercase();
    if term.contains("256color") {
        return ColorMode::Ansi256;
    }
    ColorMode::Ansi16
}

#[cfg(test)]
mod tests;
