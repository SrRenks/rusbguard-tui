use std::future::Future;
use std::sync::mpsc::{self, Receiver as EventReceiver, SyncSender, TrySendError};
use std::thread;
use std::time::Duration;

use tokio::sync::mpsc::{
    Receiver as CommandReceiver, Sender as CommandSender, channel as command_channel,
};

use crate::backend::DbusBackend;
use crate::domain::action_guard::{DeviceAction, GuardError, MutationHold, OfferId};
use crate::domain::backend::{UsbGuardBackend, UsbGuardMutationBackend};
use crate::domain::engine::{Engine, EngineError, OfferView, OperationReport};
use crate::domain::error::BackendError;
use crate::domain::identity::{ConnectionGeneration, DeviceId, RuleId};
use crate::domain::state::ReadOnlyState;

mod session;
#[cfg(test)]
mod tests;

const TICK: Duration = Duration::from_secs(1);
const RECONCILE: Duration = Duration::from_secs(30);
const EVENT_CHANNEL_CAPACITY: usize = 64;
const COMMAND_CHANNEL_CAPACITY: usize = 64;
const BACKOFF_CAP: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerCommand {
    Refresh,
    Shutdown,
    RequestDeviceOffer {
        device_id: DeviceId,
        action: DeviceAction,
    },
    RequestRuleRemovalOffer {
        rule_id: RuleId,
    },
    ConfirmOffer {
        offer_id: OfferId,
    },
    AcknowledgeHold,
}

#[derive(Debug)]
pub enum WorkerEvent {
    View(ReadOnlyState),
    Hold(Option<MutationHold>),
    Offer(Result<OfferView, EngineError>),
    Operation(Result<OperationReport, EngineError>),
    HoldAcknowledged(Result<(), EngineError>),
}

pub struct WorkerHandle {
    pub events: EventReceiver<WorkerEvent>,
    pub commands: CommandSender<WorkerCommand>,
}

pub fn spawn_system_worker() -> WorkerHandle {
    spawn_worker(|| async { DbusBackend::connect_system().await })
}

fn spawn_worker<B, F, Fut>(connect: F) -> WorkerHandle
where
    B: UsbGuardBackend + UsbGuardMutationBackend + 'static,
    F: Fn() -> Fut + Send + 'static,
    Fut: Future<Output = Result<B, BackendError>> + Send + 'static,
{
    let (event_tx, event_rx) = mpsc::sync_channel(EVENT_CHANNEL_CAPACITY);
    let (command_tx, command_rx) = command_channel(COMMAND_CHANNEL_CAPACITY);
    let spawn_error_tx = event_tx.clone();
    let spawn = thread::Builder::new()
        .name("rusbguard-engine-worker".to_owned())
        .spawn(move || {
            let mut sink = EventSink::new(event_tx);
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let mut state = ReadOnlyState::default();
                    state.set_disconnected(format!("could not start Tokio runtime: {error}"));
                    let _ = sink.send_event(&state, WorkerEvent::View(state.clone()));
                    return;
                }
            };
            runtime.block_on(run_worker(connect, command_rx, &mut sink));
        });
    if let Err(error) = spawn {
        let mut state = ReadOnlyState::default();
        state.set_disconnected(format!("could not start backend worker: {error}"));
        let _ = spawn_error_tx.try_send(WorkerEvent::View(state));
    }
    WorkerHandle {
        events: event_rx,
        commands: command_tx,
    }
}

pub(super) struct EventSink {
    sender: SyncSender<WorkerEvent>,
    pending_view: bool,
}

impl EventSink {
    fn new(sender: SyncSender<WorkerEvent>) -> Self {
        Self {
            sender,
            pending_view: false,
        }
    }

    pub(super) fn send_view(&mut self, state: &ReadOnlyState) -> bool {
        if self.pending_view {
            return true;
        }
        match self.sender.try_send(WorkerEvent::View(state.clone())) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                self.pending_view = true;
                true
            }
            Err(TrySendError::Disconnected(_)) => false,
        }
    }

    pub(super) fn flush_view(&mut self, state: &ReadOnlyState) -> bool {
        if !self.pending_view {
            return true;
        }
        match self.sender.try_send(WorkerEvent::View(state.clone())) {
            Ok(()) => {
                self.pending_view = false;
                true
            }
            Err(TrySendError::Full(_)) => true,
            Err(TrySendError::Disconnected(_)) => false,
        }
    }

    pub(super) fn send_event(&mut self, state: &ReadOnlyState, event: WorkerEvent) -> bool {
        if !self.flush_view(state) {
            return false;
        }
        self.sender.send(event).is_ok()
    }
}

async fn run_worker<B, F, Fut>(
    connect: F,
    mut commands: CommandReceiver<WorkerCommand>,
    sink: &mut EventSink,
) where
    B: UsbGuardBackend + UsbGuardMutationBackend,
    F: Fn() -> Fut,
    Fut: Future<Output = Result<B, BackendError>>,
{
    let engine = Engine::new();
    let mut generation = 0_u64;
    let mut backoff = Duration::from_secs(1);
    loop {
        engine.set_connecting();
        if !sink.send_view(&engine.state()) {
            return;
        }
        match connect().await {
            Ok(backend) => {
                generation += 1;
                engine.set_connected(ConnectionGeneration::new(generation));
                let exit = session::run_connected(backend, &engine, &mut commands, sink).await;
                let verified = exit.verified;
                engine.set_disconnected(exit.reason);
                if !sink.send_view(&engine.state()) {
                    return;
                }
                if exit.shutdown {
                    return;
                }
                if verified {
                    backoff = Duration::from_secs(1);
                }
            }
            Err(error) => {
                engine.set_disconnected(error.to_string());
                if !sink.send_view(&engine.state()) {
                    return;
                }
            }
        }

        let sleep = tokio::time::sleep(backoff);
        tokio::pin!(sleep);
        let mut flush_tick = tokio::time::interval(Duration::from_millis(100));
        flush_tick.tick().await;
        loop {
            tokio::select! {
                _ = &mut sleep => break,
                _ = flush_tick.tick() => {
                    if !sink.flush_view(&engine.state()) {
                        return;
                    }
                }
                command = commands.recv() => match command {
                    Some(WorkerCommand::Shutdown) | None => return,
                    Some(WorkerCommand::Refresh) => break,
                    Some(WorkerCommand::RequestDeviceOffer { .. })
                    | Some(WorkerCommand::RequestRuleRemovalOffer { .. }) => {
                        if !sink.send_event(
                            &engine.state(),
                            WorkerEvent::Offer(Err(EngineError::Guard(
                                GuardError::StateNotReady,
                            ))),
                        ) {
                            return;
                        }
                    }
                    Some(WorkerCommand::ConfirmOffer { .. }) => {
                        if !sink.send_event(
                            &engine.state(),
                            WorkerEvent::Operation(Err(EngineError::Guard(
                                GuardError::StateNotReady,
                            ))),
                        ) {
                            return;
                        }
                    }
                    Some(WorkerCommand::AcknowledgeHold) => {
                        let result = engine.acknowledge_hold();
                        if !sink.send_event(
                            &engine.state(),
                            WorkerEvent::HoldAcknowledged(result),
                        ) {
                            return;
                        }
                        if !sink.send_event(&engine.state(), WorkerEvent::Hold(engine.hold())) {
                            return;
                        }
                    }
                },
            }
        }
        backoff = (backoff * 2).min(BACKOFF_CAP);
    }
}
