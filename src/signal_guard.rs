//! Signal notification for terminal lifecycle cleanup.
//!
//! Tokio's Unix signal streams translate process signals into safe runtime
//! notifications. A dedicated watcher thread records the requested signal in
//! an atomic flag; the normal terminal loop restores the terminal and returns
//! a controlled exit code. No application code runs in a signal handler.

use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

/// Termination signals that request orderly terminal restoration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminationSignal {
    Hangup,
    Interrupt,
    Terminate,
}

impl TerminationSignal {
    pub const fn number(self) -> i32 {
        match self {
            Self::Hangup => libc::SIGHUP,
            Self::Interrupt => libc::SIGINT,
            Self::Terminate => libc::SIGTERM,
        }
    }

    pub const fn exit_code(self) -> u8 {
        (128 + self.number()) as u8
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Hangup => "SIGHUP",
            Self::Interrupt => "SIGINT",
            Self::Terminate => "SIGTERM",
        }
    }

    fn from_number(number: i32) -> Option<Self> {
        match number {
            libc::SIGHUP => Some(Self::Hangup),
            libc::SIGINT => Some(Self::Interrupt),
            libc::SIGTERM => Some(Self::Terminate),
            _ => None,
        }
    }
}

/// Watches catchable termination signals and reports them to the main loop.
pub struct SignalWatcher {
    signal: Arc<AtomicI32>,
}

impl SignalWatcher {
    /// Install a signal watcher thread and wait until its streams are ready.
    pub fn install() -> Result<Self, String> {
        let signal = Arc::new(AtomicI32::new(0));
        let thread_signal = Arc::clone(&signal);
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("rusbguard-signal-watcher".to_owned())
            .spawn(move || watch_signals(thread_signal, ready_tx))
            .map_err(|error| format!("could not start signal watcher: {error}"))?;
        match ready_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Self { signal }),
            Ok(Err(error)) => Err(error),
            Err(RecvTimeoutError::Timeout) => Err("signal watcher did not become ready".to_owned()),
            Err(RecvTimeoutError::Disconnected) => {
                Err("signal watcher stopped before becoming ready".to_owned())
            }
        }
    }

    /// Return the first termination signal received, if any.
    pub fn requested(&self) -> Option<TerminationSignal> {
        TerminationSignal::from_number(self.signal.load(Ordering::Acquire))
    }

    /// Clear a pending SIGINT after it was used to cancel an interactive prompt.
    /// Returns true only when the stored signal was SIGINT.
    pub fn clear_interrupt(&self) -> bool {
        self.requested() == Some(TerminationSignal::Interrupt)
            && self
                .signal
                .compare_exchange(libc::SIGINT, 0, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
    }
}

fn watch_signals(flag: Arc<AtomicI32>, ready: mpsc::SyncSender<Result<(), String>>) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            let _ = ready.send(Err(format!(
                "could not start signal watcher runtime: {error}"
            )));
            return;
        }
    };
    runtime.block_on(async move {
        use tokio::signal::unix::{SignalKind, signal};
        let mut hangup = match signal(SignalKind::hangup()) {
            Ok(stream) => stream,
            Err(error) => {
                let _ = ready.send(Err(format!("could not watch SIGHUP: {error}")));
                return;
            }
        };
        let mut interrupt = match signal(SignalKind::interrupt()) {
            Ok(stream) => stream,
            Err(error) => {
                let _ = ready.send(Err(format!("could not watch SIGINT: {error}")));
                return;
            }
        };
        let mut terminate = match signal(SignalKind::terminate()) {
            Ok(stream) => stream,
            Err(error) => {
                let _ = ready.send(Err(format!("could not watch SIGTERM: {error}")));
                return;
            }
        };
        if ready.send(Ok(())).is_err() {
            return;
        }
        loop {
            let received = tokio::select! {
                signal = hangup.recv() => signal.map(|()| TerminationSignal::Hangup),
                signal = interrupt.recv() => signal.map(|()| TerminationSignal::Interrupt),
                signal = terminate.recv() => signal.map(|()| TerminationSignal::Terminate),
            };
            let Some(received) = received else {
                break;
            };
            let _ =
                flag.compare_exchange(0, received.number(), Ordering::AcqRel, Ordering::Acquire);
            // Keep consuming signals while the normal terminal loop exits so
            // Tokio's installed handlers do not silently absorb later signals.
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn termination_exit_codes_are_conventional() {
        assert_eq!(TerminationSignal::Hangup.number(), libc::SIGHUP);
        assert_eq!(TerminationSignal::Interrupt.exit_code(), 130);
        assert_eq!(TerminationSignal::Terminate.exit_code(), 143);
        assert_eq!(TerminationSignal::Terminate.name(), "SIGTERM");
    }

    #[test]
    fn interrupt_can_be_cleared_but_termination_signals_cannot() {
        let interrupt = SignalWatcher {
            signal: Arc::new(AtomicI32::new(libc::SIGINT)),
        };
        assert!(interrupt.clear_interrupt());
        assert_eq!(interrupt.requested(), None);
        assert!(!interrupt.clear_interrupt());

        let terminate = SignalWatcher {
            signal: Arc::new(AtomicI32::new(libc::SIGTERM)),
        };
        assert!(!terminate.clear_interrupt());
        assert_eq!(terminate.requested(), Some(TerminationSignal::Terminate));
    }
}
