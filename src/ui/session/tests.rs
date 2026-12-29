use std::collections::BTreeMap;
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

#[test]
fn parses_usbguard_cli_version_and_classifies_verified_version() {
    let output = "usbguard 1.1.4 compiled with:\n  Linux audit support: enabled\n";
    assert_eq!(parse_usbguard_cli_version(output).as_deref(), Some("1.1.4"));
    assert!(UsbGuardCli::from_version("1.1.4").is_verified());
    assert!(!UsbGuardCli::from_version("1.1.3").is_verified());
    assert!(!UsbGuardCli::unavailable("missing").is_verified());
    assert_eq!(parse_usbguard_cli_version("garbage\n"), None);
    assert_eq!(parse_usbguard_cli_version("usbguard\n"), None);
}

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "rusbguard-session-test-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("temp dir");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn vars(entries: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: BTreeMap<String, String> = entries
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    move |key| map.get(key).cloned()
}

#[test]
fn reports_display_transport_and_term_without_claiming_an_agent_is_running() {
    let env = SessionEnvironment::detect_from(
        &vars(&[
            ("WAYLAND_DISPLAY", "wayland-1"),
            ("SSH_CONNECTION", "1 2 3 4"),
            ("TMUX", "1"),
            ("TERM", "xterm-256color"),
        ]),
        std::iter::empty(),
    );
    assert_eq!(env.display_summary(), "Wayland environment variable set");
    assert_eq!(
        env.transport_summary(),
        "SSH yes | tmux yes | TERM xterm-256color"
    );
    assert_eq!(env.pkttyagent_summary(), "not found in PATH");
    assert!(env.polkit_guidance().contains("desktop Polkit agent"));
    let tty = SessionEnvironment::detect_from(&vars(&[("TERM", "linux")]), std::iter::empty());
    assert!(tty.display_summary().contains("TTY/SSH or headless"));
    assert_eq!(tty.transport_summary(), "SSH no | tmux no | TERM linux");
}

#[cfg(unix)]
#[test]
fn finds_only_executable_pkttyagent_in_path_order() {
    use std::os::unix::fs::PermissionsExt;
    let first = TempDir::new();
    let second = TempDir::new();
    let non_executable = first.0.join("pkttyagent");
    fs::write(&non_executable, "not executable").expect("write");
    fs::set_permissions(&non_executable, fs::Permissions::from_mode(0o644)).expect("chmod");
    let executable = second.0.join("pkttyagent");
    fs::write(&executable, "#!/bin/sh\n").expect("write");
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).expect("chmod");
    let env = SessionEnvironment::detect_from(
        &vars(&[("TERM", "linux")]),
        [first.0.clone(), second.0.clone()],
    );
    assert_eq!(env.pkttyagent, Some(executable));
    assert_eq!(
        env.pkttyagent_summary(),
        second.0.join("pkttyagent").display().to_string()
    );
    assert!(env.polkit_guidance().contains("pkttyagent --process"));
    assert!(env.polkit_guidance().contains("--fallback"));
    assert!(env.auto_tty_agent_allowed(true, true, true));
    assert!(!env.auto_tty_agent_allowed(false, true, true));
    let graphical = SessionEnvironment::detect_from(
        &vars(&[("DISPLAY", ":0"), ("TERM", "xterm-256color")]),
        [first.0.clone(), second.0.clone()],
    );
    assert!(!graphical.auto_tty_agent_allowed(true, true, true));
}
