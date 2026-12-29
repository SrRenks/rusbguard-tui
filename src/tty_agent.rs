#![allow(unsafe_code)]
//! Temporary textual Polkit agent lifecycle for confirmed TTY mutations.
//!
//! The module only manages the `pkttyagent` child process. It never reads,
//! stores or logs passwords. Unsafe code is limited to pipe creation, fd
//! inheritance and parent-death/process cleanup around the child process.

use std::ffi::c_int;
use std::io;
use std::os::fd::RawFd;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub const REGISTRATION_TIMEOUT: Duration = Duration::from_secs(5);
const TERMINATE_GRACE: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AuthAgentMode {
    External,
    #[default]
    Auto,
}

impl AuthAgentMode {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "external" => Ok(Self::External),
            "auto" => Ok(Self::Auto),
            other => Err(format!(
                "invalid auth agent mode '{other}'; use external or auto"
            )),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::External => "external",
            Self::Auto => "auto",
        }
    }
}

pub struct TtyAgent {
    child: Option<Child>,
}

impl TtyAgent {
    pub fn spawn(program: &Path) -> Result<Self, String> {
        Self::spawn_with_timeout(program, REGISTRATION_TIMEOUT)
    }

    fn spawn_with_timeout(program: &Path, timeout: Duration) -> Result<Self, String> {
        let mut fds = [0 as c_int; 2];
        let rc = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) };
        if rc != 0 {
            return Err(format!(
                "could not create pkttyagent notification pipe: {}",
                io::Error::last_os_error()
            ));
        }
        let read_fd = OwnedFd::new(fds[0]);
        let write_fd = OwnedFd::new(fds[1]);
        let notify_fd = write_fd.raw();
        let mut command = Command::new(program);
        let process_subject = self_process_subject()?;
        command
            .arg("--notify-fd")
            .arg(notify_fd.to_string())
            .arg("--process")
            .arg(&process_subject)
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
        // SAFETY: The child-side closure runs after fork and before exec. It
        // only calls async-signal-safe fcntl and prctl syscalls.
        unsafe {
            command.pre_exec(move || {
                if libc::fcntl(notify_fd, libc::F_SETFD, 0) == -1 {
                    return Err(io::Error::last_os_error());
                }
                #[cfg(target_os = "linux")]
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut child = command
            .spawn()
            .map_err(|error| format!("could not start pkttyagent: {error}"))?;
        drop(write_fd);
        if let Err(error) = wait_for_registration(read_fd.raw(), &mut child, timeout) {
            terminate_child(&mut child);
            return Err(error);
        }
        drop(read_fd);
        Ok(Self { child: Some(child) })
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            terminate_child(&mut child);
        }
    }
}

impl Drop for TtyAgent {
    fn drop(&mut self) {
        self.stop();
    }
}

struct OwnedFd {
    fd: RawFd,
}

impl OwnedFd {
    fn new(fd: RawFd) -> Self {
        Self { fd }
    }

    fn raw(&self) -> RawFd {
        self.fd
    }
}

impl Drop for OwnedFd {
    fn drop(&mut self) {
        // SAFETY: OwnedFd exclusively owns this descriptor.
        let _ = unsafe { libc::close(self.fd) };
    }
}

fn wait_for_registration(fd: RawFd, child: &mut Child, timeout: Duration) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Err("timed out waiting for pkttyagent to register".to_owned());
        }
        let remaining = deadline.duration_since(now);
        let timeout_ms = remaining.as_millis().clamp(1, i32::MAX as u128) as c_int;
        let mut poll_fd = libc::pollfd {
            fd,
            events: libc::POLLHUP | libc::POLLERR | libc::POLLIN,
            revents: 0,
        };
        // SAFETY: poll_fd is a valid pollfd for this call.
        let rc = unsafe { libc::poll(&mut poll_fd, 1, timeout_ms) };
        if rc < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(format!(
                "could not wait for pkttyagent registration: {error}"
            ));
        }
        if rc == 0 {
            continue;
        }
        if poll_fd.revents & libc::POLLNVAL != 0 {
            return Err("pkttyagent notification descriptor became invalid".to_owned());
        }
        if poll_fd.revents & (libc::POLLHUP | libc::POLLERR) != 0 {
            return registration_result(child);
        }
        if poll_fd.revents & libc::POLLIN != 0 {
            let mut byte = 0_u8;
            // SAFETY: byte is a valid one-byte buffer for this read.
            let read = unsafe { libc::read(fd, (&mut byte as *mut u8).cast(), 1) };
            if read == 0 {
                return registration_result(child);
            }
        }
    }
}

fn registration_result(child: &mut Child) -> Result<(), String> {
    // pkttyagent closes the notify fd on registration, but a failed process
    // also closes it during exit. Give an exiting child a short window to be
    // reaped so exit 126/127 is reported as a registration failure.
    for attempt in 0..4 {
        match child.try_wait() {
            Ok(Some(status)) => {
                return Err(format!("pkttyagent exited before registration: {status}"));
            }
            Ok(None) if attempt < 3 => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(None) => return Ok(()),
            Err(error) => return Err(format!("could not check pkttyagent status: {error}")),
        }
    }
    Ok(())
}

fn terminate_child(child: &mut Child) {
    let pid = child.id() as libc::pid_t;
    // SAFETY: pid belongs to the live child we own. SIGTERM asks pkttyagent to
    // stop; SIGCONT resumes it if it is stopped in the background.
    unsafe {
        libc::kill(pid, libc::SIGTERM);
        libc::kill(pid, libc::SIGCONT);
    }
    let deadline = Instant::now() + TERMINATE_GRACE;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn self_process_subject() -> Result<String, String> {
    let stat = std::fs::read_to_string("/proc/self/stat")
        .map_err(|error| format!("could not read /proc/self/stat: {error}"))?;
    let start_time = parse_process_start_time(&stat)
        .ok_or_else(|| "could not parse process start time from /proc/self/stat".to_owned())?;
    Ok(format!("{},{}", std::process::id(), start_time))
}

fn parse_process_start_time(stat: &str) -> Option<&str> {
    let command_end = stat.rfind(')')?;
    let fields = stat.get(command_end + 1..)?.split_whitespace();
    fields.into_iter().nth(19)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_SCRIPT: AtomicU64 = AtomicU64::new(0);

    struct TempScript {
        dir: PathBuf,
        path: PathBuf,
    }

    impl TempScript {
        fn new(name: &str, body: &str) -> Self {
            let id = NEXT_SCRIPT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "rusbguard-tty-agent-test-{}-{id}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("temp dir");
            let path = dir.join(name);
            fs::write(&path, body).expect("write script");
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod");
            Self { dir, path }
        }
    }

    impl Drop for TempScript {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn auth_agent_mode_parses_supported_values() {
        assert_eq!(
            AuthAgentMode::parse("external").expect("external"),
            AuthAgentMode::External
        );
        assert_eq!(
            AuthAgentMode::parse("AUTO").expect("auto"),
            AuthAgentMode::Auto
        );
        assert!(AuthAgentMode::parse("always").is_err());
    }

    #[test]
    fn spawn_waits_for_registration_and_binds_the_exact_process_subject() {
        let script = TempScript::new(
            "pkttyagent",
            "#!/bin/bash\n\
             [ \"$1\" = \"--notify-fd\" ] || exit 111\n\
             [ \"$3\" = \"--process\" ] || exit 112\n\
             [ \"$#\" -eq 4 ] || exit 113\n\
             case \"$4\" in *,[0-9]*) ;; *) exit 114;; esac\n\
             eval \"exec $2>&-\"\n\
             exec sleep 30\n",
        );
        let mut agent = TtyAgent::spawn_with_timeout(&script.path, Duration::from_secs(2))
            .expect("agent should register");
        agent.stop();
    }

    #[test]
    fn parses_process_start_time_with_parenthesized_comm() {
        let stat =
            "12345 (name with ) chars) S 1 1 1 0 -1 4194560 0 0 0 0 0 0 0 0 20 0 1 0 987654 0 0";
        assert_eq!(parse_process_start_time(stat), Some("987654"));
        let subject = self_process_subject().expect("self subject");
        assert!(subject.contains(','));
    }

    #[test]
    fn spawn_reports_early_exit_and_timeout_without_leaking_a_child() {
        let failing = TempScript::new("pkttyagent-fail", "#!/bin/sh\nexit 127\n");
        let error = match TtyAgent::spawn_with_timeout(&failing.path, Duration::from_secs(2)) {
            Ok(_) => panic!("failing agent must not register"),
            Err(error) => error,
        };
        assert!(error.contains("exited before registration"), "{error}");

        let hanging = TempScript::new("pkttyagent-hang", "#!/bin/sh\nexec sleep 30\n");
        let error = match TtyAgent::spawn_with_timeout(&hanging.path, Duration::from_millis(50)) {
            Ok(_) => panic!("hanging agent must time out"),
            Err(error) => error,
        };
        assert!(error.contains("timed out"), "{error}");
    }
}
