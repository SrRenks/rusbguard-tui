use std::io::IsTerminal;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use tokio::sync::mpsc::error::TrySendError;

use rusbguard_tui::domain::action_guard::OfferId;
use rusbguard_tui::signal_guard::{SignalWatcher, TerminationSignal};
use rusbguard_tui::terminal_guard::TerminalGuard;
use rusbguard_tui::tty_agent::{AuthAgentMode, TtyAgent};
use rusbguard_tui::ui::render::terminal_too_small;
use rusbguard_tui::ui::{App, ColorPolicy, Theme, UiAction, render};
use rusbguard_tui::worker::{WorkerCommand, WorkerEvent, WorkerHandle, spawn_system_worker};

/// Result of the terminal lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOutcome {
    Completed,
    Signal(TerminationSignal),
}

const IDLE_POLL: Duration = Duration::from_millis(100);
const PERIODIC_REDRAW: Duration = Duration::from_secs(1);
const ANIMATION_REDRAW: Duration = Duration::from_millis(90);

pub fn run(color_policy: ColorPolicy, auth_mode: AuthAgentMode) -> Result<RunOutcome, String> {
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
    let result = run_loop(
        &mut terminal,
        &mut app,
        &mut worker,
        &watcher,
        &mut guard,
        auth_mode,
    );
    guard.restore();
    result
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    app: &mut App,
    worker: &mut WorkerHandle,
    watcher: &SignalWatcher,
    guard: &mut TerminalGuard,
    auth_mode: AuthAgentMode,
) -> Result<RunOutcome, String> {
    let mut dirty = true;
    let mut last_draw = Instant::now();
    let mut worker_stopped = false;
    loop {
        if let Some(signal) = watcher.requested() {
            let _ = worker.commands.try_send(WorkerCommand::Shutdown);
            return Ok(RunOutcome::Signal(signal));
        }
        let now = Instant::now();
        let expired = app.poll_timeouts(now);
        let events_changed = drain_worker_events(worker, app, &mut worker_stopped);
        app.clamp_selection();
        dirty |= expired || events_changed;
        if should_redraw(
            dirty,
            app.needs_periodic_redraw(),
            app.has_active_animation(),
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
                    match action {
                        UiAction::ConfirmOffer { offer_id } => {
                            match handle_confirmation(
                                terminal, app, worker, watcher, guard, offer_id, auth_mode,
                            )? {
                                Some(signal) => return Ok(RunOutcome::Signal(signal)),
                                None => {
                                    last_draw = Instant::now();
                                }
                            }
                        }
                        other => {
                            if dispatch_action(worker, app, other) {
                                return Ok(RunOutcome::Completed);
                            }
                        }
                    }
                }
                Event::Resize(width, height) => {
                    app.on_resize(width, height);
                    dirty = true;
                }
                _ => {}
            }
        }
    }
}

fn should_redraw(dirty: bool, periodic: bool, animation: bool, since_last_draw: Duration) -> bool {
    dirty
        || (animation && since_last_draw >= ANIMATION_REDRAW)
        || (periodic && since_last_draw >= PERIODIC_REDRAW)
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

fn should_use_tty_agent(app: &App, auth_mode: AuthAgentMode) -> bool {
    tty_agent_allowed(
        app,
        auth_mode,
        std::io::stdin().is_terminal(),
        std::io::stdout().is_terminal(),
        std::io::stderr().is_terminal(),
    )
}

fn tty_agent_allowed(
    app: &App,
    auth_mode: AuthAgentMode,
    stdin_tty: bool,
    stdout_tty: bool,
    stderr_tty: bool,
) -> bool {
    auth_mode == AuthAgentMode::Auto
        && app
            .session()
            .auto_tty_agent_allowed(stdin_tty, stdout_tty, stderr_tty)
}

fn handle_confirmation(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    app: &mut App,
    worker: &mut WorkerHandle,
    watcher: &SignalWatcher,
    guard: &mut TerminalGuard,
    offer_id: OfferId,
    auth_mode: AuthAgentMode,
) -> Result<Option<TerminationSignal>, String> {
    if !should_use_tty_agent(app, auth_mode) {
        send_command(
            worker,
            app,
            WorkerCommand::ConfirmOffer { offer_id },
            "Confirmation",
        );
        return Ok(None);
    }
    let Some(pkttyagent) = app.session().pkttyagent.clone() else {
        send_command(
            worker,
            app,
            WorkerCommand::ConfirmOffer { offer_id },
            "Confirmation",
        );
        return Ok(None);
    };

    guard.suspend()?;
    if let Err(error) = write_tty_auth_notice() {
        guard.resume()?;
        let _ = reset_screen(terminal);
        app.command_failed(format!(
            "Could not print TTY authentication instructions: {error}. Action was not sent."
        ));
        return Ok(None);
    }
    let mut agent = match TtyAgent::spawn(&pkttyagent) {
        Ok(agent) => agent,
        Err(error) => {
            guard.resume()?;
            reset_screen(terminal)?;
            app.command_failed(format!(
                "TTY authentication agent could not start: {error}. Action was not sent."
            ));
            return Ok(None);
        }
    };

    match worker
        .commands
        .try_send(WorkerCommand::ConfirmOffer { offer_id })
    {
        Ok(()) => {}
        Err(TrySendError::Full(_)) => {
            agent.stop();
            guard.resume()?;
            reset_screen(terminal)?;
            app.command_failed("Confirmation was not sent: worker command queue is full.");
            return Ok(None);
        }
        Err(TrySendError::Closed(_)) => {
            agent.stop();
            guard.resume()?;
            reset_screen(terminal)?;
            app.worker_stopped();
            return Ok(None);
        }
    }

    let mut buffered = Vec::new();
    let mut disconnected = false;
    loop {
        if let Some(signal) = watcher.requested() {
            if signal == TerminationSignal::Interrupt {
                agent.stop();
                guard.resume()?;
                reset_screen(terminal)?;
                watcher.clear_interrupt();
                for event in buffered.drain(..) {
                    apply_worker_event(app, event);
                }
                if disconnected {
                    app.worker_stopped();
                }
                app.set_notice(
                    "Authentication cancelled; waiting for operation outcome.".to_owned(),
                );
                return Ok(None);
            }
            agent.stop();
            guard.resume()?;
            let _ = reset_screen(terminal);
            let _ = worker.commands.try_send(WorkerCommand::Shutdown);
            return Ok(Some(signal));
        }
        match worker.events.recv_timeout(Duration::from_millis(50)) {
            Ok(event) => {
                let operation = matches!(event, WorkerEvent::Operation(_));
                buffered.push(event);
                if operation {
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                disconnected = true;
                break;
            }
        }
    }

    agent.stop();
    guard.resume()?;
    reset_screen(terminal)?;
    for event in buffered {
        apply_worker_event(app, event);
    }
    if disconnected {
        app.worker_stopped();
    }
    Ok(None)
}

fn reset_screen(terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>) -> Result<(), String> {
    let size = terminal
        .size()
        .map_err(|error| format!("terminal size failed: {error}"))?;
    terminal
        .resize(ratatui::layout::Rect::new(0, 0, size.width, size.height))
        .map_err(|error| format!("terminal redraw reset failed: {error}"))
}

fn write_tty_auth_notice() -> std::io::Result<()> {
    use std::io::Write;
    let mut stdout = std::io::stdout();
    writeln!(stdout)?;
    writeln!(stdout, "Polkit authentication required for USBGuard.")?;
    writeln!(
        stdout,
        "Type your account password at the prompt below and press Enter."
    )?;
    writeln!(
        stdout,
        "Press Ctrl+C to cancel authentication and return to the TUI.\n"
    )?;
    stdout.flush()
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
    if terminal_too_small(width, height) && !quit_shortcut {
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
            apply_key_event(&mut app, block, 39, 10),
            UiAction::None
        ));
        assert!(matches!(
            apply_key_event(&mut app, enter, 40, 9),
            UiAction::None
        ));
        let help = KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE);
        assert!(matches!(
            apply_key_event(&mut app, help, 59, 16),
            UiAction::None
        ));
        assert_eq!(app.modal().map(|modal| modal.kind()), Some("help"));
        let quit = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE);
        let mut tiny_app = App::new();
        assert!(matches!(
            apply_key_event(&mut tiny_app, quit, 39, 10),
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
        assert!(should_redraw(true, false, false, Duration::ZERO));
        assert!(!should_redraw(false, false, false, Duration::from_secs(10)));
        assert!(!should_redraw(
            false,
            true,
            false,
            Duration::from_millis(999)
        ));
        assert!(should_redraw(false, true, false, PERIODIC_REDRAW));
        assert!(!should_redraw(
            false,
            false,
            true,
            Duration::from_millis(89)
        ));
        assert!(should_redraw(false, false, true, ANIMATION_REDRAW));
        assert!(should_redraw(true, false, false, Duration::from_millis(1)));
    }

    #[test]
    fn external_auth_mode_never_enables_automatic_tty_agent() {
        let app = App::new();
        assert!(!tty_agent_allowed(
            &app,
            AuthAgentMode::External,
            true,
            true,
            true
        ));
    }
}
