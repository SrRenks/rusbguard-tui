//! Session/authorization environment detection for diagnostics only.
//!
//! Presence of DISPLAY/WAYLAND_DISPLAY is not proof of a running Polkit agent.
//! This module reports facts about the environment and never changes Polkit,
//! D-Bus or process credentials.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEnvironment {
    pub wayland_display: bool,
    pub x11_display: bool,
    pub ssh: bool,
    pub tmux: bool,
    pub term: Option<String>,
    pub pkttyagent: Option<PathBuf>,
}

impl SessionEnvironment {
    pub fn detect() -> Self {
        let var = |name: &str| std::env::var(name).ok();
        let path = std::env::var_os("PATH").unwrap_or_default();
        Self::detect_from(&var, std::env::split_paths(&path))
    }

    pub fn detect_from<F, I>(var: &F, path_dirs: I) -> Self
    where
        F: Fn(&str) -> Option<String>,
        I: IntoIterator<Item = PathBuf>,
    {
        let set = |name: &str| var(name).is_some_and(|value| !value.trim().is_empty());
        Self {
            wayland_display: set("WAYLAND_DISPLAY"),
            x11_display: set("DISPLAY"),
            ssh: set("SSH_CONNECTION") || set("SSH_TTY"),
            tmux: set("TMUX"),
            term: var("TERM")
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty()),
            pkttyagent: find_executable("pkttyagent", path_dirs),
        }
    }

    pub fn display_summary(&self) -> String {
        match (self.wayland_display, self.x11_display) {
            (true, true) => "Wayland and X11 environment variables set".to_owned(),
            (true, false) => "Wayland environment variable set".to_owned(),
            (false, true) => "X11 environment variable set".to_owned(),
            (false, false) => "no DISPLAY/WAYLAND_DISPLAY (TTY/SSH or headless)".to_owned(),
        }
    }

    pub fn transport_summary(&self) -> String {
        format!(
            "SSH {} | tmux {} | TERM {}",
            yes_no(self.ssh),
            yes_no(self.tmux),
            self.term.as_deref().unwrap_or("unset")
        )
    }

    pub fn pkttyagent_summary(&self) -> String {
        match &self.pkttyagent {
            Some(path) => path.display().to_string(),
            None => "not found in PATH".to_owned(),
        }
    }

    pub fn polkit_guidance(&self) -> String {
        match &self.pkttyagent {
            Some(_) => "Desktop Polkit agent preferred. On TTY/SSH without one, run `pkttyagent --process <rusbguard-tui-pid>` in another terminal (`--fallback` avoids replacing an existing agent).".to_owned(),
            None => "Use the desktop Polkit agent; pkttyagent is not in PATH for textual TTY/SSH authentication.".to_owned(),
        }
    }
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn find_executable(name: &str, path_dirs: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    for dir in path_dirs {
        let candidate = dir.join(name);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.is_file()
        && path
            .metadata()
            .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

#[cfg(test)]
mod tests;
