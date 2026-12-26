use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use futures_util::stream;

use crate::domain::action_guard::{
    DeviceAction, MutationOutcome, VerifiedDeviceTarget, VerifiedRuleTarget,
};
use crate::domain::backend::{
    BackendEvent, BackendEventStream, DeviceQuery, MutationCallResult, RawDevice, RawRule,
    UsbGuardBackend, UsbGuardMutationBackend,
};
use crate::domain::engine::EngineError;
use crate::domain::error::BackendError;
use crate::domain::identity::DeviceId;
use crate::domain::state::{ConnectionStatus, EventKind};

use super::{WorkerCommand, WorkerEvent, WorkerHandle, spawn_worker};

#[derive(Default)]
struct Shared {
    devices: std::sync::Mutex<Vec<RawDevice>>,
    rules: std::sync::Mutex<Vec<RawRule>>,
    parameter: std::sync::Mutex<String>,
    events: std::sync::Mutex<Option<tokio::sync::mpsc::UnboundedSender<BackendEvent>>>,
    devices_error: std::sync::Mutex<Option<BackendError>>,
    connector_calls: AtomicUsize,
    dropped_signals: AtomicU64,
    mutation_calls: AtomicUsize,
    mutation_result: std::sync::Mutex<Option<MutationCallResult>>,
    mutation_delay: std::sync::Mutex<Option<Duration>>,
}

impl Shared {
    fn new() -> Arc<Self> {
        let shared = Arc::new(Self::default());
        *shared.devices.lock().unwrap() = vec![RawDevice {
            id: DeviceId::new(1),
            rule: "allow id 1:2 serial \"SERIAL-TEST\" name \"Keyboard\"".to_owned(),
        }];
        *shared.parameter.lock().unwrap() = "block".to_owned();
        shared
    }

    fn send_event(&self, event: BackendEvent) {
        if let Some(sender) = self.events.lock().unwrap().as_ref() {
            let _ = sender.send(event);
        }
    }
}

struct FakeBackend {
    shared: Arc<Shared>,
    events: std::sync::Mutex<Option<tokio::sync::mpsc::UnboundedReceiver<BackendEvent>>>,
}

impl UsbGuardBackend for FakeBackend {
    async fn list_devices(&self, query: &DeviceQuery) -> Result<Vec<RawDevice>, BackendError> {
        match query {
            DeviceQuery::All => {
                if let Some(error) = self.shared.devices_error.lock().unwrap().clone() {
                    return Err(error);
                }
                Ok(self.shared.devices.lock().unwrap().clone())
            }
            DeviceQuery::MatchSelector(_) => Ok(Vec::new()),
        }
    }

    async fn list_rules(&self, _label: &str) -> Result<Vec<RawRule>, BackendError> {
        Ok(self.shared.rules.lock().unwrap().clone())
    }

    async fn get_parameter(&self, _name: &str) -> Result<String, BackendError> {
        Ok(self.shared.parameter.lock().unwrap().clone())
    }

    fn subscribe_events(&self) -> Result<BackendEventStream, BackendError> {
        let receiver = self
            .events
            .lock()
            .unwrap()
            .take()
            .ok_or_else(|| BackendError::Subscription("already subscribed".to_owned()))?;
        Ok(Box::pin(stream::unfold(
            receiver,
            |mut receiver| async move { receiver.recv().await.map(|event| (event, receiver)) },
        )))
    }

    fn take_dropped_signal_count(&self) -> u64 {
        self.shared.dropped_signals.swap(0, Ordering::SeqCst)
    }
}

impl UsbGuardMutationBackend for FakeBackend {
    async fn apply_temporary_device_policy(
        &self,
        target: VerifiedDeviceTarget<'_>,
    ) -> MutationCallResult {
        let parts = target.into_parts();
        self.shared.mutation_calls.fetch_add(1, Ordering::SeqCst);
        let delay = *self.shared.mutation_delay.lock().unwrap();
        if let Some(delay) = delay {
            tokio::time::sleep(delay).await;
        }
        let result = self
            .shared
            .mutation_result
            .lock()
            .unwrap()
            .clone()
            .unwrap_or(MutationCallResult::Accepted);
        let mut devices = self.shared.devices.lock().unwrap();
        if result == MutationCallResult::Accepted
            && let Some(device) = devices
                .iter_mut()
                .find(|device| device.id == parts.device_id)
        {
            let rest = device
                .rule
                .split_once(char::is_whitespace)
                .map(|(_, rest)| rest)
                .unwrap_or("");
            device.rule = format!("{} {rest}", parts.action.as_str());
        }
        result
    }

    async fn remove_rule(&self, target: VerifiedRuleTarget<'_>) -> MutationCallResult {
        let parts = target.into_parts();
        self.shared
            .rules
            .lock()
            .unwrap()
            .retain(|rule| rule.id != parts.rule_id);
        MutationCallResult::Accepted
    }
}

fn spawn_fake_worker(shared: Arc<Shared>) -> WorkerHandle {
    spawn_worker(move || {
        let shared = Arc::clone(&shared);
        async move {
            let call = shared.connector_calls.fetch_add(1, Ordering::SeqCst) + 1;
            let _ = call;
            let (event_tx, event_rx) = tokio::sync::mpsc::unbounded_channel();
            *shared.events.lock().unwrap() = Some(event_tx);
            Ok(FakeBackend {
                shared: Arc::clone(&shared),
                events: std::sync::Mutex::new(Some(event_rx)),
            })
        }
    })
}

fn recv_until<F>(events: &Receiver<WorkerEvent>, timeout: Duration, mut predicate: F) -> WorkerEvent
where
    F: FnMut(&WorkerEvent) -> bool,
{
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match events.recv_timeout(remaining) {
            Ok(event) if predicate(&event) => return event,
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => panic!("timed out waiting for worker event"),
            Err(RecvTimeoutError::Disconnected) => panic!("worker event channel disconnected"),
        }
    }
}

fn shutdown(handle: &WorkerHandle) {
    let _ = handle.commands.try_send(WorkerCommand::Shutdown);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match handle.events.recv_timeout(remaining) {
            Ok(_) => {}
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => panic!("worker did not stop after shutdown"),
        }
    }
}

fn is_ready_view(event: &WorkerEvent) -> bool {
    matches!(
        event,
        WorkerEvent::View(state)
            if state.status() == ConnectionStatus::Connected && state.is_mutation_ready()
    )
}

#[test]
fn worker_engine_accepts_offer_and_confirm_commands_and_publishes_views() {
    let shared = Shared::new();
    let handle = spawn_fake_worker(Arc::clone(&shared));
    recv_until(&handle.events, Duration::from_secs(2), is_ready_view);

    handle
        .commands
        .try_send(WorkerCommand::RequestDeviceOffer {
            device_id: DeviceId::new(1),
            action: DeviceAction::Block,
        })
        .unwrap();
    let offer = match recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(event, WorkerEvent::Offer(_))
    }) {
        WorkerEvent::Offer(result) => result.unwrap(),
        _ => unreachable!(),
    };
    assert_eq!(offer.offer.id().get(), 1);

    handle
        .commands
        .try_send(WorkerCommand::ConfirmOffer {
            offer_id: offer.offer.id(),
        })
        .unwrap();
    let report = match recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(event, WorkerEvent::Operation(_))
    }) {
        WorkerEvent::Operation(result) => result.unwrap(),
        _ => unreachable!(),
    };
    assert_eq!(report.outcome, MutationOutcome::ObservedApplied);
    assert_eq!(shared.connector_calls.load(Ordering::SeqCst), 1);
    shutdown(&handle);
}

#[test]
fn worker_reconnects_when_service_owner_changes() {
    let shared = Shared::new();
    let handle = spawn_fake_worker(Arc::clone(&shared));
    recv_until(&handle.events, Duration::from_secs(2), is_ready_view);
    shared.send_event(BackendEvent::ServiceOwnerChanged {
        has_owner: false,
        owner: None,
    });
    recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(
            event,
            WorkerEvent::View(state) if state.status() == ConnectionStatus::Disconnected
        )
    });
    recv_until(&handle.events, Duration::from_secs(4), |event| {
        is_ready_view(event) && shared.connector_calls.load(Ordering::SeqCst) >= 2
    });
    assert!(shared.connector_calls.load(Ordering::SeqCst) >= 2);
    shutdown(&handle);
}

#[test]
fn worker_does_not_publish_connected_view_when_initial_service_read_fails() {
    let shared = Shared::new();
    *shared.devices_error.lock().unwrap() =
        Some(BackendError::Unavailable("service absent".to_owned()));
    let handle = spawn_fake_worker(Arc::clone(&shared));
    recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(
            event,
            WorkerEvent::View(state) if state.status() == ConnectionStatus::Disconnected
        )
    });
    // Drain whatever is immediately queued and ensure no Connected snapshot was emitted.
    while let Ok(event) = handle.events.try_recv() {
        if let WorkerEvent::View(state) = event {
            assert_ne!(state.status(), ConnectionStatus::Connected);
        }
    }
    assert!(shared.connector_calls.load(Ordering::SeqCst) >= 1);
    shutdown(&handle);
}

#[test]
fn worker_rejects_mutation_commands_while_disconnected() {
    let shared = Shared::new();
    *shared.devices_error.lock().unwrap() =
        Some(BackendError::Unavailable("service absent".to_owned()));
    let handle = spawn_fake_worker(Arc::clone(&shared));
    recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(
            event,
            WorkerEvent::View(state) if state.status() == ConnectionStatus::Disconnected
        )
    });
    handle
        .commands
        .try_send(WorkerCommand::RequestDeviceOffer {
            device_id: DeviceId::new(1),
            action: DeviceAction::Block,
        })
        .unwrap();
    let rejected = recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(event, WorkerEvent::Offer(Err(_)))
    });
    assert!(matches!(rejected, WorkerEvent::Offer(Err(_))));
    shutdown(&handle);
}

#[test]
fn worker_records_a_gap_when_signal_queue_drops_events() {
    let shared = Shared::new();
    let handle = spawn_fake_worker(Arc::clone(&shared));
    recv_until(&handle.events, Duration::from_secs(2), is_ready_view);
    shared.dropped_signals.store(3, Ordering::SeqCst);
    handle.commands.try_send(WorkerCommand::Refresh).unwrap();
    let gap_view = recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(
            event,
            WorkerEvent::View(state)
                if state
                    .events()
                    .iter()
                    .any(|event| event.kind == EventKind::SignalGap)
                    && !state.is_mutation_ready()
        )
    });
    let gap_revision = match gap_view {
        WorkerEvent::View(state) => state.snapshot_revision(),
        _ => unreachable!(),
    };
    let recovered = recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(
            event,
            WorkerEvent::View(state)
                if state.is_mutation_ready()
                    && state.snapshot_revision() > gap_revision
        )
    });
    assert!(matches!(recovered, WorkerEvent::View(_)));
    shutdown(&handle);
}

#[test]
fn worker_handles_refresh_during_inflight_mutation_once() {
    let shared = Shared::new();
    *shared.mutation_delay.lock().unwrap() = Some(Duration::from_millis(400));
    let handle = spawn_fake_worker(Arc::clone(&shared));
    recv_until(&handle.events, Duration::from_secs(2), is_ready_view);

    handle
        .commands
        .try_send(WorkerCommand::RequestDeviceOffer {
            device_id: DeviceId::new(1),
            action: DeviceAction::Block,
        })
        .unwrap();
    let offer = match recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(event, WorkerEvent::Offer(_))
    }) {
        WorkerEvent::Offer(result) => result.unwrap(),
        _ => unreachable!(),
    };
    handle
        .commands
        .try_send(WorkerCommand::ConfirmOffer {
            offer_id: offer.offer.id(),
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while shared.mutation_calls.load(Ordering::SeqCst) == 0 {
        assert!(Instant::now() < deadline, "mutation did not start");
        std::thread::sleep(Duration::from_millis(5));
    }

    handle.commands.try_send(WorkerCommand::Refresh).unwrap();
    recv_until(&handle.events, Duration::from_millis(250), |event| {
        matches!(
            event,
            WorkerEvent::View(state)
                if state.is_mutation_ready()
                    && state.snapshot_revision() > offer.snapshot_revision
        )
    });

    let report = match recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(event, WorkerEvent::Operation(_))
    }) {
        WorkerEvent::Operation(result) => result.unwrap(),
        _ => unreachable!(),
    };
    assert_eq!(report.outcome, MutationOutcome::ObservedApplied);
    assert!(!report.hold_active);
    assert_eq!(shared.mutation_calls.load(Ordering::SeqCst), 1);
    shutdown(&handle);
}

#[test]
fn worker_stays_responsive_and_delivers_inflight_outcome_on_shutdown() {
    let shared = Shared::new();
    *shared.mutation_result.lock().unwrap() = Some(MutationCallResult::OutcomeUnknown(
        crate::domain::backend::MutationUncertainty::TimeoutAfterDispatch("in flight".to_owned()),
    ));
    *shared.mutation_delay.lock().unwrap() = Some(Duration::from_millis(400));
    let handle = spawn_fake_worker(Arc::clone(&shared));
    recv_until(&handle.events, Duration::from_secs(2), is_ready_view);

    handle
        .commands
        .try_send(WorkerCommand::RequestDeviceOffer {
            device_id: DeviceId::new(1),
            action: DeviceAction::Block,
        })
        .unwrap();
    let offer = match recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(event, WorkerEvent::Offer(_))
    }) {
        WorkerEvent::Offer(result) => result.unwrap(),
        _ => unreachable!(),
    };
    handle
        .commands
        .try_send(WorkerCommand::ConfirmOffer {
            offer_id: offer.offer.id(),
        })
        .unwrap();

    let deadline = Instant::now() + Duration::from_secs(2);
    while shared.mutation_calls.load(Ordering::SeqCst) == 0 {
        assert!(Instant::now() < deadline, "mutation did not start");
        std::thread::sleep(Duration::from_millis(5));
    }
    handle
        .commands
        .try_send(WorkerCommand::RequestDeviceOffer {
            device_id: DeviceId::new(1),
            action: DeviceAction::Allow,
        })
        .unwrap();
    recv_until(&handle.events, Duration::from_millis(250), |event| {
        matches!(
            event,
            WorkerEvent::Offer(Err(EngineError::MutationInProgress))
        )
    });

    shared.send_event(BackendEvent::ExceptionMessage {
        context: "during mutation".to_owned(),
        object: "test".to_owned(),
        reason: "event loop responsive".to_owned(),
    });
    recv_until(&handle.events, Duration::from_millis(250), |event| {
        matches!(
            event,
            WorkerEvent::View(state)
                if state
                    .events()
                    .iter()
                    .any(|event| event.kind == EventKind::Exception)
        )
    });

    handle.commands.try_send(WorkerCommand::Shutdown).unwrap();
    let report = match recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(event, WorkerEvent::Operation(_))
    }) {
        WorkerEvent::Operation(result) => result.unwrap(),
        _ => unreachable!(),
    };
    assert_eq!(report.outcome, MutationOutcome::OutcomeUnknown);
    assert!(report.hold_active);
    assert_eq!(shared.mutation_calls.load(Ordering::SeqCst), 1);
    shutdown(&handle);
}
