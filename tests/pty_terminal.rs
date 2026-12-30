use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::fd::{FromRawFd, RawFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

struct Pty {
    master: RawFd,
    slave: RawFd,
}

impl Drop for Pty {
    fn drop(&mut self) {
        unsafe {
            libc::close(self.master);
            libc::close(self.slave);
        }
    }
}

fn open_pty(rows: u16, cols: u16) -> Pty {
    let mut master: RawFd = -1;
    let mut slave: RawFd = -1;
    let size = libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let rc = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null(),
            &size,
        )
    };
    assert_eq!(rc, 0, "openpty failed: {}", std::io::Error::last_os_error());
    let flags = unsafe { libc::fcntl(master, libc::F_GETFL) };
    unsafe {
        libc::fcntl(master, libc::F_SETFL, flags | libc::O_NONBLOCK);
        libc::fcntl(master, libc::F_SETFD, libc::FD_CLOEXEC);
        libc::fcntl(slave, libc::F_SETFD, libc::FD_CLOEXEC);
    }
    Pty { master, slave }
}

fn duplicate(fd: RawFd) -> File {
    let duplicated = unsafe { libc::dup(fd) };
    assert!(duplicated >= 0, "dup failed");
    unsafe { File::from_raw_fd(duplicated) }
}

fn attach_pty(command: &mut Command, pty: &Pty) {
    command
        .stdin(Stdio::from(duplicate(pty.slave)))
        .stdout(Stdio::from(duplicate(pty.slave)))
        .stderr(Stdio::from(duplicate(pty.slave)));
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            libc::ioctl(0, libc::TIOCSCTTY, 0);
            Ok(())
        });
    }
}

fn isolated_binary() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rusbguard-tui"));
    command
        .env("TERM", "xterm-256color")
        .env(
            "DBUS_SYSTEM_BUS_ADDRESS",
            "unix:path=/tmp/rusbguard-tui-nonexistent-system-bus",
        )
        .env_remove("DBUS_SESSION_BUS_ADDRESS");
    command
}

fn save_termios(fd: RawFd) -> libc::termios {
    let mut termios = std::mem::MaybeUninit::<libc::termios>::uninit();
    let rc = unsafe { libc::tcgetattr(fd, termios.as_mut_ptr()) };
    assert_eq!(rc, 0, "tcgetattr failed");
    unsafe { termios.assume_init() }
}

fn assert_termios_restored(fd: RawFd, original: &libc::termios) {
    let current = save_termios(fd);
    assert_eq!(current.c_iflag, original.c_iflag, "c_iflag not restored");
    assert_eq!(current.c_oflag, original.c_oflag, "c_oflag not restored");
    assert_eq!(current.c_cflag, original.c_cflag, "c_cflag not restored");
    assert_eq!(current.c_lflag, original.c_lflag, "c_lflag not restored");
    assert_eq!(current.c_cc, original.c_cc, "c_cc not restored");
    assert_eq!(current.c_line, original.c_line, "c_line not restored");
}

fn wait_exit(child: &mut Child, timeout: Duration) -> ExitStatus {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait().expect("try_wait") {
            return status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("child did not exit within {timeout:?}");
        }
        sleep(Duration::from_millis(20));
    }
}

fn read_available(fd: RawFd) -> Vec<u8> {
    let mut output = Vec::new();
    let mut buffer = [0_u8; 4096];
    loop {
        let count = unsafe { libc::read(fd, buffer.as_mut_ptr().cast(), buffer.len()) };
        if count > 0 {
            output.extend_from_slice(&buffer[..count as usize]);
        } else if count == 0 {
            break;
        } else {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::WouldBlock {
                break;
            }
            if error.raw_os_error() == Some(libc::EIO) {
                break;
            }
            break;
        }
    }
    output
}

fn wait_for_output(pty: &Pty, timeout: Duration) -> Vec<u8> {
    let deadline = Instant::now() + timeout;
    let mut collected = Vec::new();
    while Instant::now() < deadline {
        collected.extend(read_available(pty.master));
        if !collected.is_empty() {
            return collected;
        }
        sleep(Duration::from_millis(20));
    }
    panic!("no terminal output within {timeout:?}");
}

fn wait_until_contains(pty: &Pty, needle: &[u8], timeout: Duration) -> Vec<u8> {
    let deadline = Instant::now() + timeout;
    let mut collected = Vec::new();
    while Instant::now() < deadline {
        collected.extend(read_available(pty.master));
        if collected
            .windows(needle.len())
            .any(|window| window == needle)
        {
            return collected;
        }
        sleep(Duration::from_millis(20));
    }
    panic!(
        "terminal output did not contain {:?}; got {} bytes: {:?}",
        String::from_utf8_lossy(needle),
        collected.len(),
        String::from_utf8_lossy(&collected)
    );
}

fn write_master(fd: RawFd, bytes: &[u8]) {
    let written = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
    assert_eq!(written as usize, bytes.len(), "pty write failed");
}

fn set_winsize(fd: RawFd, rows: u16, cols: u16) {
    let size = libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let rc = unsafe { libc::ioctl(fd, libc::TIOCSWINSZ, &size) };
    assert_eq!(rc, 0, "TIOCSWINSZ failed");
}

#[test]
fn tui_quits_and_restores_terminal_on_pty() {
    let pty = open_pty(30, 100);
    let original = save_termios(pty.slave);
    let mut command = isolated_binary();
    attach_pty(&mut command, &pty);
    let mut child = command.spawn().expect("spawn binary");
    let output = wait_for_output(&pty, Duration::from_secs(5));
    assert!(
        output.windows(8).any(|window| window == b"\x1b[?1049h"),
        "alternate screen was not entered"
    );
    sleep(Duration::from_millis(200));
    write_master(pty.master, b"q");
    let status = wait_exit(&mut child, Duration::from_secs(5));
    assert!(status.success(), "TUI exited with {status}");
    let tail = read_available(pty.master);
    assert!(
        tail.windows(8).any(|window| window == b"\x1b[?1049l"),
        "alternate screen was not left on quit"
    );
    assert_termios_restored(pty.slave, &original);
}

#[test]
fn initialization_failure_restores_terminal_raw_mode() {
    let pty = open_pty(30, 100);
    let original = save_termios(pty.slave);
    let full = OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("open /dev/full");
    let mut command = isolated_binary();
    command
        .stdin(Stdio::from(duplicate(pty.slave)))
        .stdout(Stdio::from(full))
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("spawn binary");
    let status = wait_exit(&mut child, Duration::from_secs(5));
    assert!(!status.success(), "expected initialization failure");
    let mut stderr = String::new();
    if let Some(mut pipe) = child.stderr.take() {
        let _ = pipe.read_to_string(&mut stderr);
    }
    assert!(
        stderr.contains("terminal") || stderr.contains("screen"),
        "unexpected stderr: {stderr}"
    );
    assert_termios_restored(pty.slave, &original);
}

#[test]
fn resize_keeps_process_alive_and_terminal_restored_on_quit() {
    let pty = open_pty(30, 100);
    let original = save_termios(pty.slave);
    let mut command = isolated_binary();
    attach_pty(&mut command, &pty);
    let mut child = command.spawn().expect("spawn binary");
    let _ = wait_until_contains(&pty, b"Devices", Duration::from_secs(5));
    let _ = read_available(pty.master);
    set_winsize(pty.master, 20, 80);
    unsafe {
        libc::kill(child.id() as libc::pid_t, libc::SIGWINCH);
    }
    let normal = wait_until_contains(&pty, b"Enter/i", Duration::from_secs(3));
    assert!(!String::from_utf8_lossy(&normal).contains("Terminal too small"));
    let _ = read_available(pty.master);
    set_winsize(pty.master, 12, 50);
    unsafe {
        libc::kill(child.id() as libc::pid_t, libc::SIGWINCH);
    }
    let compact = wait_until_contains(&pty, b"? Help", Duration::from_secs(3));
    let compact_text = String::from_utf8_lossy(&compact);
    assert!(!compact_text.contains("Terminal too small"));
    assert!(!compact_text.contains("USBGuard TUI"));
    let _ = read_available(pty.master);
    set_winsize(pty.master, 9, 39);
    unsafe {
        libc::kill(child.id() as libc::pid_t, libc::SIGWINCH);
    }
    let _ = wait_until_contains(&pty, b"40x10", Duration::from_secs(3));
    let _ = read_available(pty.master);
    set_winsize(pty.master, 30, 100);
    unsafe {
        libc::kill(child.id() as libc::pid_t, libc::SIGWINCH);
    }
    let _ = wait_until_contains(&pty, b"Enter/i", Duration::from_secs(3));
    assert!(
        child.try_wait().expect("try_wait").is_none(),
        "TUI exited after resize"
    );
    write_master(pty.master, b"q");
    let status = wait_exit(&mut child, Duration::from_secs(5));
    assert!(status.success(), "TUI exited with {status}");
    assert_termios_restored(pty.slave, &original);
}

fn external_signal_restores_terminal(signal: i32, expected_code: i32) {
    let pty = open_pty(30, 100);
    let original = save_termios(pty.slave);
    let mut command = isolated_binary();
    attach_pty(&mut command, &pty);
    let mut child = command.spawn().expect("spawn binary");
    let output = wait_for_output(&pty, Duration::from_secs(5));
    assert!(
        output.windows(8).any(|window| window == b"\x1b[?1049h"),
        "alternate screen was not entered"
    );
    sleep(Duration::from_millis(100));
    unsafe {
        libc::kill(child.id() as libc::pid_t, signal);
    }
    let status = wait_exit(&mut child, Duration::from_secs(5));
    assert_eq!(
        status.code(),
        Some(expected_code),
        "unexpected exit status after signal {signal}: {status}"
    );
    let tail = read_available(pty.master);
    assert!(
        tail.windows(8).any(|window| window == b"\x1b[?1049l"),
        "alternate screen was not left on signal {signal}"
    );
    assert_termios_restored(pty.slave, &original);
}

#[test]
fn sigterm_restores_terminal() {
    external_signal_restores_terminal(libc::SIGTERM, 128 + libc::SIGTERM);
}

#[test]
fn sighup_restores_terminal() {
    external_signal_restores_terminal(libc::SIGHUP, 128 + libc::SIGHUP);
}

#[test]
fn external_sigint_restores_terminal() {
    external_signal_restores_terminal(libc::SIGINT, 128 + libc::SIGINT);
}

#[test]
#[ignore]
fn pty_draw_error_helper() {
    if std::env::var("RUSBGUARD_TUI_DRAW_HELPER").is_err() {
        return;
    }
    use ratatui::Terminal;
    use ratatui::backend::CrosstermBackend;
    use std::io::Write;
    let mut guard = rusbguard_tui::terminal_guard::TerminalGuard::enter().expect("guard");
    let backend = CrosstermBackend::new(std::io::stdout());
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal
        .draw(|frame| {
            frame.render_widget(
                ratatui::widgets::Paragraph::new("FIRST-FRAME-MARKER"),
                frame.area(),
            );
        })
        .expect("first draw");
    let _ = std::io::stdout().flush();
    sleep(Duration::from_millis(400));
    let result = terminal.draw(|frame| {
        frame.render_widget(
            ratatui::widgets::Paragraph::new("second frame"),
            frame.area(),
        );
    });
    if result.is_ok() {
        std::process::exit(2);
    }
    guard.restore();
    std::process::exit(0);
}

#[test]
fn draw_error_after_start_restores_terminal() {
    let pty = open_pty(30, 100);
    let original = save_termios(pty.slave);
    let mut command = Command::new(std::env::current_exe().expect("current exe"));
    command
        .arg("--exact")
        .arg("pty_draw_error_helper")
        .arg("--ignored")
        .arg("--nocapture")
        .env("RUSBGUARD_TUI_DRAW_HELPER", "1")
        .stdin(Stdio::from(duplicate(pty.slave)))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            libc::ioctl(0, libc::TIOCSCTTY, 0);
            Ok(())
        });
    }
    let mut child = command.spawn().expect("spawn draw helper");
    let mut stdout = child.stdout.take().expect("piped stdout");
    let mut captured = Vec::new();
    let mut buffer = [0_u8; 512];
    let marker = b"FIRST-FRAME-MARKER";
    while !captured
        .windows(marker.len())
        .any(|window| window == marker)
    {
        let count = stdout.read(&mut buffer).expect("read first frame");
        if count == 0 {
            break;
        }
        captured.extend_from_slice(&buffer[..count]);
    }
    assert!(
        captured
            .windows(marker.len())
            .any(|window| window == marker),
        "helper did not render first frame; bytes={captured:?}"
    );
    drop(stdout);
    let status = wait_exit(&mut child, Duration::from_secs(10));
    let mut stderr_text = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut stderr_text);
    }
    assert!(
        status.success(),
        "draw-error helper exited with {status}; stderr={stderr_text}"
    );
    assert_termios_restored(pty.slave, &original);
}

#[test]
#[ignore]
fn pty_panic_helper() {
    if std::env::var("RUSBGUARD_TUI_PTY_HELPER").is_err() {
        return;
    }
    let _guard = rusbguard_tui::terminal_guard::TerminalGuard::enter().expect("terminal guard");
    panic!("intentional panic for terminal restoration test");
}

#[test]
fn panic_restores_terminal_raw_mode() {
    let pty = open_pty(24, 80);
    let original = save_termios(pty.slave);
    let mut command = Command::new(std::env::current_exe().expect("current exe"));
    command
        .arg("--exact")
        .arg("pty_panic_helper")
        .arg("--ignored")
        .arg("--nocapture")
        .env("RUSBGUARD_TUI_PTY_HELPER", "1");
    attach_pty(&mut command, &pty);
    let mut child = command.spawn().expect("spawn helper");
    let status = wait_exit(&mut child, Duration::from_secs(10));
    assert!(!status.success(), "panic helper should fail");
    assert_termios_restored(pty.slave, &original);
}

#[test]
fn tui_starts_and_quits_in_tty_like_and_graphical_like_environments() {
    let cases: [(&str, &[(&str, &str)]); 2] = [
        ("linux-no-color", &[("TERM", "linux"), ("NO_COLOR", "1")]),
        (
            "wayland-truecolor",
            &[
                ("TERM", "xterm-256color"),
                ("COLORTERM", "truecolor"),
                ("WAYLAND_DISPLAY", "wayland-1"),
            ],
        ),
    ];
    for (label, envs) in cases {
        let pty = open_pty(30, 100);
        let original = save_termios(pty.slave);
        let mut command = isolated_binary();
        for (key, value) in envs {
            command.env(key, value);
        }
        for key in [
            "DISPLAY",
            "SSH_CONNECTION",
            "SSH_TTY",
            "TMUX",
            "RUSBGUARD_TUI_COLOR",
        ] {
            command.env_remove(key);
        }
        attach_pty(&mut command, &pty);
        let mut child = command.spawn().expect("spawn binary");
        let output = wait_for_output(&pty, Duration::from_secs(5));
        assert!(
            output.windows(8).any(|window| window == b"\x1b[?1049h"),
            "{label}: alternate screen was not entered"
        );
        sleep(Duration::from_millis(200));
        write_master(pty.master, b"q");
        let status = wait_exit(&mut child, Duration::from_secs(5));
        assert!(status.success(), "{label}: TUI exited with {status}");
        assert_termios_restored(pty.slave, &original);
    }
}

#[test]
#[ignore]
fn pty_suspend_helper() {
    if std::env::var("RUSBGUARD_TUI_SUSPEND_HELPER").is_err() {
        return;
    }
    use ratatui::Terminal;
    use ratatui::backend::CrosstermBackend;
    use std::io::Write;
    let mut guard = rusbguard_tui::terminal_guard::TerminalGuard::enter().expect("terminal guard");
    let backend = CrosstermBackend::new(std::io::stdout());
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal
        .draw(|frame| {
            frame.render_widget(
                ratatui::widgets::Paragraph::new("BEFORE-SUSPEND"),
                frame.area(),
            );
        })
        .expect("first draw");
    let _ = std::io::stdout().flush();
    sleep(Duration::from_millis(150));
    guard.suspend().expect("suspend terminal");
    println!("AFTER-SUSPEND-MARKER");
    let _ = std::io::stdout().flush();
    sleep(Duration::from_millis(250));
    guard.resume().expect("resume terminal");
    let size = terminal.size().expect("terminal size");
    terminal
        .resize(ratatui::layout::Rect::new(0, 0, size.width, size.height))
        .expect("reset terminal screen");
    terminal
        .draw(|frame| {
            frame.render_widget(
                ratatui::widgets::Paragraph::new("AFTER-RESUME"),
                frame.area(),
            );
        })
        .expect("second draw");
    let _ = std::io::stdout().flush();
    sleep(Duration::from_millis(150));
    guard.restore();
    std::process::exit(0);
}

fn collect_until(pty: &Pty, marker: &[u8], timeout: Duration) -> Vec<u8> {
    let deadline = Instant::now() + timeout;
    let mut collected = Vec::new();
    while Instant::now() < deadline {
        collected.extend(read_available(pty.master));
        if collected
            .windows(marker.len())
            .any(|window| window == marker)
        {
            return collected;
        }
        sleep(Duration::from_millis(20));
    }
    panic!("marker not observed within {timeout:?}; bytes={collected:?}");
}

#[test]
fn terminal_guard_suspend_resume_restores_terminal_and_reenters_tui() {
    let pty = open_pty(30, 100);
    let original = save_termios(pty.slave);
    let mut command = Command::new(std::env::current_exe().expect("current exe"));
    command
        .arg("--exact")
        .arg("pty_suspend_helper")
        .arg("--ignored")
        .arg("--nocapture")
        .env("RUSBGUARD_TUI_SUSPEND_HELPER", "1");
    attach_pty(&mut command, &pty);
    let mut child = command.spawn().expect("spawn suspend helper");
    let before = collect_until(&pty, b"AFTER-SUSPEND-MARKER", Duration::from_secs(5));
    assert!(
        before.windows(8).any(|window| window == b"\x1b[?1049l"),
        "helper did not leave alternate screen for suspended prompt"
    );
    assert_termios_restored(pty.slave, &original);
    let status = wait_exit(&mut child, Duration::from_secs(5));
    assert!(status.success(), "suspend helper exited with {status}");
    let tail = read_available(pty.master);
    assert!(
        tail.windows(8).any(|window| window == b"\x1b[?1049h"),
        "helper did not re-enter alternate screen after resume"
    );
    assert_termios_restored(pty.slave, &original);
}
