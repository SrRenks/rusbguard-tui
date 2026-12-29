#![allow(unsafe_code)]
//! Terminal raw-mode and screen restoration guard.
//!
//! Unsafe code is limited to `tcgetattr` and `tcsetattr` on stdin so the
//! original termios structure can be restored exactly after any exit or panic
//! path.

use std::cell::{Cell, RefCell};
use std::io::{self, Write};
use std::sync::Once;

use crossterm::cursor::{Hide, Show};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};

thread_local! {
    static SAVED_TERMIOS: RefCell<Option<libc::termios>> = const { RefCell::new(None) };
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
}

static PANIC_HOOK: Once = Once::new();

/// Owns terminal mode changes and restores the terminal when dropped.
pub struct TerminalGuard {
    active: bool,
    suspended: bool,
}

impl TerminalGuard {
    /// Enter raw mode and the alternate screen, restoring on any failure.
    pub fn enter() -> Result<Self, String> {
        install_panic_hook();
        let saved = read_termios().ok_or_else(|| {
            "stdin is not a terminal or terminal attributes are unavailable".to_owned()
        })?;
        SAVED_TERMIOS.with(|slot| *slot.borrow_mut() = Some(saved));
        ACTIVE.with(|active| active.set(true));
        let mut guard = Self {
            active: true,
            suspended: false,
        };
        if let Err(error) = enable_raw_mode() {
            guard.restore();
            return Err(format!("could not enable terminal raw mode: {error}"));
        }
        if let Err(error) = write_command(EnterAlternateScreen) {
            guard.restore();
            return Err(format!("could not enter alternate screen: {error}"));
        }
        if let Err(error) = write_command(Hide) {
            guard.restore();
            return Err(format!("could not hide terminal cursor: {error}"));
        }
        Ok(guard)
    }

    /// Leave raw mode and the alternate screen while an external prompt runs.
    ///
    /// The saved termios remains available for [`Self::resume`] and for the
    /// final restore. Calling this while already suspended is a no-op.
    pub fn suspend(&mut self) -> Result<(), String> {
        if !self.active || self.suspended {
            return Ok(());
        }
        let result = (|| -> Result<(), String> {
            write_command(Show)
                .map_err(|error| format!("could not show terminal cursor: {error}"))?;
            write_command(LeaveAlternateScreen)
                .map_err(|error| format!("could not leave alternate screen: {error}"))?;
            disable_raw_mode().map_err(|error| format!("could not disable raw mode: {error}"))?;
            apply_saved_termios()
        })();
        if result.is_err() {
            restore_terminal();
            self.active = false;
            self.suspended = false;
        } else {
            self.suspended = true;
        }
        result
    }

    /// Re-enter raw mode and the alternate screen after a suspended prompt.
    pub fn resume(&mut self) -> Result<(), String> {
        if !self.active || !self.suspended {
            return Ok(());
        }
        let result = (|| -> Result<(), String> {
            enable_raw_mode().map_err(|error| format!("could not enable raw mode: {error}"))?;
            write_command(EnterAlternateScreen)
                .map_err(|error| format!("could not enter alternate screen: {error}"))?;
            write_command(Hide).map_err(|error| format!("could not hide terminal cursor: {error}"))
        })();
        if result.is_err() {
            restore_terminal();
            self.active = false;
            self.suspended = false;
        } else {
            self.suspended = false;
        }
        result
    }

    /// Restore the terminal immediately; Drop calls this as a fallback.
    pub fn restore(&mut self) {
        if self.active {
            restore_terminal();
            self.active = false;
            self.suspended = false;
        }
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        self.restore();
    }
}

fn read_termios() -> Option<libc::termios> {
    let mut termios = std::mem::MaybeUninit::<libc::termios>::uninit();
    // SAFETY: tcgetattr initializes the termios structure when it returns 0.
    let result = unsafe { libc::tcgetattr(libc::STDIN_FILENO, termios.as_mut_ptr()) };
    if result == 0 {
        // SAFETY: tcgetattr returned success and initialized the value.
        Some(unsafe { termios.assume_init() })
    } else {
        None
    }
}

fn write_command(command: impl crossterm::Command) -> io::Result<()> {
    let mut stdout = io::stdout();
    execute!(stdout, command)?;
    stdout.flush()
}

fn restore_terminal() {
    let mut stdout = io::stdout();
    let _ = execute!(stdout, Show, LeaveAlternateScreen);
    let _ = stdout.flush();
    let _ = disable_raw_mode();
    let saved = SAVED_TERMIOS.with(|slot| slot.borrow_mut().take());
    if let Some(termios) = saved {
        // SAFETY: termios is a saved valid structure for this terminal.
        let _ = unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &termios) };
    }
    ACTIVE.with(|active| active.set(false));
}

fn apply_saved_termios() -> Result<(), String> {
    SAVED_TERMIOS.with(|slot| {
        let saved = slot.borrow();
        let Some(termios) = saved.as_ref() else {
            return Err("terminal attributes are unavailable for restoration".to_owned());
        };
        // SAFETY: termios is a saved valid structure for this terminal.
        let result = unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, termios) };
        if result == 0 {
            Ok(())
        } else {
            Err(format!(
                "could not restore terminal attributes: {}",
                io::Error::last_os_error()
            ))
        }
    })
}

fn install_panic_hook() {
    PANIC_HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if ACTIVE.with(|active| active.get()) {
                restore_terminal();
            }
            previous(info);
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entering_without_a_terminal_fails_without_changing_state() {
        assert!(TerminalGuard::enter().is_err());
        assert!(!ACTIVE.with(|active| active.get()));
    }
}
