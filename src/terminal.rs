use std::sync::mpsc::TryRecvError;
use std::time::Duration;

use crossterm::event::{self, Event, KeyEventKind};
use ratatui::DefaultTerminal;

use usbguard_tui_rs::ui::{App, UiAction, render};

use crate::runtime::{WorkerCommand, WorkerEvent, WorkerHandle, spawn_system_worker};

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
                        let _ = worker.commands.send(WorkerCommand::Shutdown);
                        return Ok(());
                    }
                    UiAction::Refresh => {
                        if worker.commands.send(WorkerCommand::Refresh).is_err() {
                            app.state_mut()
                                .set_disconnected("backend worker is no longer running");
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
        WorkerEvent::Connecting => app.state_mut().set_connecting(),
        WorkerEvent::Connected(generation) => {
            app.state_mut().set_connected(generation);
        }
        WorkerEvent::Disconnected(detail) => {
            app.state_mut().set_disconnected(detail);
        }
        WorkerEvent::Devices(devices) => {
            app.state_mut().replace_devices(devices);
            app.clamp_selection();
        }
        WorkerEvent::Rules(rules) => {
            app.state_mut().replace_rules(rules);
            app.clamp_selection();
        }
        WorkerEvent::ImplicitPolicyTarget(value) => {
            app.state_mut().set_implicit_policy_target(value);
        }
        WorkerEvent::Backend(event) => {
            app.state_mut().record_event(event);
        }
        WorkerEvent::RejectAnalysis(analysis) => {
            app.state_mut().set_reject_analysis(analysis);
        }
        WorkerEvent::DeviceReadError(detail) => {
            app.state_mut().mark_devices_stale(detail);
        }
        WorkerEvent::RuleReadError(detail) => {
            app.state_mut().mark_rules_stale(detail);
        }
        WorkerEvent::ParameterReadError(detail) => {
            app.state_mut()
                .set_error(format!("ImplicitPolicyTarget: {detail}"));
        }
    }
}
