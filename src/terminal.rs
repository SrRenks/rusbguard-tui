use std::sync::mpsc::TryRecvError;
use std::time::Duration;

use crossterm::event::{self, Event, KeyEventKind};
use ratatui::DefaultTerminal;

use usbguard_tui_rs::ui::{App, UiAction, render};
use usbguard_tui_rs::worker::{WorkerCommand, WorkerEvent, WorkerHandle, spawn_system_worker};

pub fn run() -> Result<(), String> {
    let mut worker = spawn_system_worker();
    let mut app = App::new();
    let mut terminal =
        ratatui::try_init().map_err(|error| format!("could not initialize terminal: {error}"))?;
    let result = run_loop(&mut terminal, &mut app, &mut worker);
    ratatui::restore();
    result
}

fn run_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    worker: &mut WorkerHandle,
) -> Result<(), String> {
    loop {
        drain_worker_events(worker, app);
        app.clamp_selection();
        terminal
            .draw(|frame| render(frame, app))
            .map_err(|error| format!("terminal draw failed: {error}"))?;

        if event::poll(Duration::from_millis(100))
            .map_err(|error| format!("terminal poll failed: {error}"))?
        {
            let event = event::read().map_err(|error| format!("terminal read failed: {error}"))?;
            if let Event::Key(key) = event {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                match app.handle_key(key) {
                    UiAction::Quit => {
                        let _ = worker.commands.try_send(WorkerCommand::Shutdown);
                        return Ok(());
                    }
                    UiAction::Refresh => {
                        match worker.commands.try_send(WorkerCommand::Refresh) {
                            Ok(()) => {}
                            Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                                // Bounded command backpressure: the periodic
                                // reconcile tick will refresh soon.
                            }
                            Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                                app.state_mut()
                                    .set_disconnected("backend worker is no longer running");
                            }
                        }
                    }
                    UiAction::None => {}
                }
            }
        }
    }
}

fn drain_worker_events(worker: &WorkerHandle, app: &mut App) {
    loop {
        match worker.events.try_recv() {
            Ok(message) => apply_worker_event(app, message),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                app.state_mut().set_disconnected("backend worker stopped");
                return;
            }
        }
    }
}

fn apply_worker_event(app: &mut App, message: WorkerEvent) {
    match message {
        WorkerEvent::View(state) => app.replace_state(state),
        WorkerEvent::Offer(_) | WorkerEvent::Operation(_) | WorkerEvent::HoldAcknowledged(_) => {
            // Mutation controls are intentionally not present in this phase.
        }
    }
}
