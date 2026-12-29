//! Session/authorization environment detection for diagnostics only.
//!
//! Presence of DISPLAY/WAYLAND_DISPLAY is not proof of a running Polkit agent.
//! This module reports facts about the environment. It reads the USBGuard CLI
//! version only when the manual permanent-policy warning needs a command
//! preview; it never changes Polkit, D-Bus or process credentials.

use std::path::{Path, PathBuf};
use std::process::Command;

pub const VERIFIED_USBGUARD_CLI_VERSION: &str = "1.1.4";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsbGuardCliVersion {
    Verified(String),
    Unsupported(String),
    Unavailable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbGuardCli {
    version: UsbGuardCliVersion,
}

impl UsbGuardCli {
    pub fn detect() -> Self {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let Some(executable) = find_executable("usbguard", std::env::split_paths(&path)) else {
            return Self::unavailable("usbguard CLI not found in PATH");
        };
        match Command::new(&executable).arg("--version").output() {
            Ok(output) if output.status.success() => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                match parse_usbguard_cli_version(&stdout) {
                    Some(version) => Self::from_version(version),
                    None => Self::unavailable("USBGuard CLI version output could not be parsed"),
                }
            }
            Ok(output) => {
                Self::unavailable(format!("usbguard --version exited with {}", output.status))
            }
            Err(error) => Self::unavailable(format!("could not run usbguard --version: {error}")),
        }
    }

    pub fn from_version(version: impl Into<String>) -> Self {
        let version = version.into().trim().to_owned();
        let status = if version == VERIFIED_USBGUARD_CLI_VERSION {
            UsbGuardCliVersion::Verified(version)
        } else {
            UsbGuardCliVersion::Unsupported(version)
        };
        Self { version: status }
    }

    pub fn unavailable(reason: impl Into<String>) -> Self {
        Self {
            version: UsbGuardCliVersion::Unavailable(reason.into()),
        }
    }

    pub fn is_verified(&self) -> bool {
        matches!(self.version, UsbGuardCliVersion::Verified(_))
    }

    pub fn summary(&self) -> String {
        match &self.version {
            UsbGuardCliVersion::Verified(version) => {
                format!("USBGuard CLI {version} detected and verified")
            }
            UsbGuardCliVersion::Unsupported(version) => format!(
                "USBGuard CLI {version} detected; command syntax is verified only for {VERIFIED_USBGUARD_CLI_VERSION}"
            ),
            UsbGuardCliVersion::Unavailable(reason) => {
                format!("USBGuard CLI version unavailable: {reason}")
            }
        }
    }
}

pub fn parse_usbguard_cli_version(output: &str) -> Option<String> {
    let line = output.lines().next()?.trim();
    let mut fields = line.split_whitespace();
    (fields.next()? == "usbguard").then_some(())?;
    let version = fields.next()?;
    (!version.is_empty()).then(|| version.to_owned())
}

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

    /// Auto TTY fallback is limited to interactive local terminals without a
    /// graphical display environment. Desktop sessions keep their session agent.
    pub fn auto_tty_agent_allowed(
        &self,
        stdin_tty: bool,
        stdout_tty: bool,
        stderr_tty: bool,
    ) -> bool {
        stdin_tty
            && stdout_tty
            && stderr_tty
            && !self.wayland_display
            && !self.x11_display
            && self.pkttyagent.is_some()
    }

    pub fn polkit_guidance(&self) -> String {
        match &self.pkttyagent {
            Some(_) => "Desktop Polkit agent preferred. On TTY/SSH without one, run `pkttyagent --process <rusbguard-tui-pid> --fallback` in another terminal, or start with `--auth-agent auto` for a temporary TTY agent.".to_owned(),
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
