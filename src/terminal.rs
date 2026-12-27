use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use tokio::sync::mpsc::error::TrySendError;

use rusbguard_tui::signal_guard::{SignalWatcher, TerminationSignal};
use rusbguard_tui::terminal_guard::TerminalGuard;
use rusbguard_tui::ui::{
    App, ColorPolicy, MIN_TERMINAL_HEIGHT, MIN_TERMINAL_WIDTH, Theme, UiAction, render,
};
use rusbguard_tui::worker::{WorkerCommand, WorkerEvent, WorkerHandle, spawn_system_worker};

/// Result of the terminal lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOutcome {
    Completed,
    Signal(TerminationSignal),
}

const IDLE_POLL: Duration = Duration::from_millis(100);
const PERIODIC_REDRAW: Duration = Duration::from_secs(1);

pub fn run(color_policy: ColorPolicy) -> Result<RunOutcome, String> {
    let watcher = SignalWatcher::install()?;
    if let Some(signal) = watcher.requested() {
        return Ok(RunOutcome::Signal(signal));
    }
    let mut guard = TerminalGuard::enter()?;
    let backend = CrosstermBackend::new(std::io::stdout());
    let mut terminal = Terminal::new(backend)
        .map_err(|error| format!("could not initialize terminal screen: {error}"))?;
    let mut worker = spawn_system_worker();
    let mut app = App::with_theme(Theme::from_mode(color_policy.resolve()));
    let result = run_loop(&mut terminal, &mut app, &mut worker, &watcher);
    guard.restore();
    result
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    app: &mut App,
    worker: &mut WorkerHandle,
    watcher: &SignalWatcher,
) -> Result<RunOutcome, String> {
    let mut dirty = true;
    let mut last_draw = Instant::now();
    let mut worker_stopped = false;
    loop {
        if let Some(signal) = watcher.requested() {
            let _ = worker.commands.try_send(WorkerCommand::Shutdown);
            return Ok(RunOutcome::Signal(signal));
        }
        let expired = app.poll_timeouts(Instant::now());
        let events_changed = drain_worker_events(worker, app, &mut worker_stopped);
        app.clamp_selection();
        dirty |= expired || events_changed;
        let now = Instant::now();
        if should_redraw(
            dirty,
            app.needs_periodic_redraw(),
            now.duration_since(last_draw),
        ) {
            terminal
                .draw(|frame| render(frame, app))
                .map_err(|error| format!("terminal draw failed: {error}"))?;
            dirty = false;
            last_draw = Instant::now();
        }
        let size = terminal
            .size()
            .map_err(|error| format!("terminal size failed: {error}"))?;

        if event::poll(IDLE_POLL).map_err(|error| format!("terminal poll failed: {error}"))? {
            let event = event::read().map_err(|error| format!("terminal read failed: {error}"))?;
            match event {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    dirty = true;
                    let action = apply_key_event(app, key, size.width, size.height);
                    if dispatch_action(worker, app, action) {
                        return Ok(RunOutcome::Completed);
                    }
                }
                Event::Resize(_, _) => dirty = true,
                _ => {}
            }
        }
    }
}

fn should_redraw(dirty: bool, periodic: bool, since_last_draw: Duration) -> bool {
    dirty || (periodic && since_last_draw >= PERIODIC_REDRAW)
}

fn dispatch_action(worker: &mut WorkerHandle, app: &mut App, action: UiAction) -> bool {
    match action {
        UiAction::None => false,
        UiAction::Quit => {
            let _ = worker.commands.try_send(WorkerCommand::Shutdown);
            true
        }
        UiAction::Refresh => {
            send_command(worker, app, WorkerCommand::Refresh, "Refresh");
            false
        }
        UiAction::RequestDeviceOffer { device_id, action } => {
            send_command(
                worker,
                app,
                WorkerCommand::RequestDeviceOffer { device_id, action },
                "Action request",
            );
            false
        }
        UiAction::RequestRuleRemovalOffer { rule_id } => {
            send_command(
                worker,
                app,
                WorkerCommand::RequestRuleRemovalOffer { rule_id },
                "Rule-removal request",
            );
            false
        }
        UiAction::ConfirmOffer { offer_id } => {
            send_command(
                worker,
                app,
                WorkerCommand::ConfirmOffer { offer_id },
                "Confirmation",
            );
            false
        }
        UiAction::AcknowledgeHold => {
            send_command(
                worker,
                app,
                WorkerCommand::AcknowledgeHold,
                "Hold acknowledgement",
            );
            false
        }
    }
}

fn send_command(worker: &WorkerHandle, app: &mut App, command: WorkerCommand, label: &str) {
    let refresh_only = matches!(command, WorkerCommand::Refresh);
    match worker.commands.try_send(command) {
        Ok(()) => {}
        Err(TrySendError::Full(_)) => {
            let message = format!("{label} was not sent: worker command queue is full.");
            if refresh_only {
                app.set_notice(message);
            } else {
                app.command_failed(message);
            }
        }
        Err(TrySendError::Closed(_)) => {
            app.worker_stopped();
        }
    }
}

fn drain_worker_events(worker: &WorkerHandle, app: &mut App, worker_stopped: &mut bool) -> bool {
    let mut changed = false;
    loop {
        match worker.events.try_recv() {
            Ok(message) => {
                apply_worker_event(app, message);
                changed = true;
            }
            Err(TryRecvError::Empty) => return changed,
            Err(TryRecvError::Disconnected) => {
                if !*worker_stopped {
                    *worker_stopped = true;
                    app.worker_stopped();
                    changed = true;
                }
                return changed;
            }
        }
    }
}

fn apply_worker_event(app: &mut App, message: WorkerEvent) {
    match message {
        WorkerEvent::View(state) => app.replace_state(state),
        WorkerEvent::Hold(hold) => app.apply_hold(hold),
        WorkerEvent::Offer(result) => app.apply_offer(result),
        WorkerEvent::Operation(result) => app.apply_operation(result),
        WorkerEvent::HoldAcknowledged(result) => app.apply_hold_ack(result),
    }
}

fn apply_key_event(app: &mut App, key: KeyEvent, width: u16, height: u16) -> UiAction {
    let quit_shortcut = (key.modifiers.contains(KeyModifiers::CONTROL)
        && key.code == KeyCode::Char('c'))
        || key.code == KeyCode::Char('q');
    if (width < MIN_TERMINAL_WIDTH || height < MIN_TERMINAL_HEIGHT) && !quit_shortcut {
        UiAction::None
    } else {
        app.handle_key(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_keys_are_ignored_while_terminal_is_too_small() {
        let mut app = App::new();
        let block = KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE);
        let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        assert!(matches!(
            apply_key_event(&mut app, block, 59, 16),
            UiAction::None
        ));
        assert!(matches!(
            apply_key_event(&mut app, enter, 60, 15),
            UiAction::None
        ));
        let quit = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE);
        assert!(matches!(
            apply_key_event(&mut app, quit, 59, 16),
            UiAction::Quit
        ));
        let mut app = App::new();
        assert!(matches!(
            apply_key_event(&mut app, quit, 60, 16),
            UiAction::Quit
        ));
    }

    #[test]
    fn redraw_schedule_skips_idle_frames_but_honors_changes_and_clock_ui() {
        assert!(should_redraw(true, false, Duration::ZERO));
        assert!(!should_redraw(false, false, Duration::from_secs(10)));
        assert!(!should_redraw(false, true, Duration::from_millis(999)));
        assert!(should_redraw(false, true, PERIODIC_REDRAW));
        assert!(should_redraw(false, true, Duration::from_secs(2)));
        assert!(should_redraw(true, false, Duration::from_millis(1)));
    }
}
