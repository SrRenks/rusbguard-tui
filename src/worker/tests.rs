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
use crate::domain::state::{ConnectionStatus, EVENT_HISTORY_CAPACITY, EventKind};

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
    stream_delivered: AtomicUsize,
    mutation_result: std::sync::Mutex<Option<MutationCallResult>>,
    mutation_delay: std::sync::Mutex<Option<Duration>>,
    block_reads: std::sync::atomic::AtomicBool,
    blocked_reads: AtomicUsize,
    read_gate: tokio::sync::Notify,
}

impl Shared {
    fn new() -> Arc<Self> {
        let shared = Arc::new(Self::default());
        *shared.devices.lock().unwrap() = vec![RawDevice {
            id: DeviceId::new(1),
            rule: "allow id 1:2 serial \"SERIAL-TEST\" name \"Keyboard\"".to_owned(),
            metadata: None,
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
                if self.shared.block_reads.load(Ordering::SeqCst) {
                    self.shared.blocked_reads.fetch_add(1, Ordering::SeqCst);
                    self.shared.read_gate.notified().await;
                }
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
        let shared = Arc::clone(&self.shared);
        Ok(Box::pin(stream::unfold(receiver, move |mut receiver| {
            let shared = Arc::clone(&shared);
            async move {
                receiver.recv().await.map(|event| {
                    shared.stream_delivered.fetch_add(1, Ordering::SeqCst);
                    (event, receiver)
                })
            }
        })))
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
    let mut saw_higher_revision_view = false;
    let deadline = Instant::now() + Duration::from_secs(2);
    let report = loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match handle.events.recv_timeout(remaining) {
            Ok(WorkerEvent::View(state)) => {
                if state.is_mutation_ready() && state.snapshot_revision() > offer.snapshot_revision
                {
                    saw_higher_revision_view = true;
                }
            }
            Ok(WorkerEvent::Operation(result)) => break result.unwrap(),
            Ok(_) => {}
            Err(error) => panic!("timed out waiting for serialized reconciliation: {error}"),
        }
    };
    assert!(saw_higher_revision_view);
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
    let hold_event = recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(event, WorkerEvent::Hold(Some(_)))
    });
    assert!(matches!(
        hold_event,
        WorkerEvent::Hold(Some(hold)) if hold.is_reconciled()
    ));
    shutdown(&handle);
}

#[test]
fn worker_reports_hold_and_acknowledgement_updates() {
    let shared = Shared::new();
    *shared.mutation_result.lock().unwrap() = Some(MutationCallResult::OutcomeUnknown(
        crate::domain::backend::MutationUncertainty::TimeoutAfterDispatch("unknown".to_owned()),
    ));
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
    recv_until(
        &handle.events,
        Duration::from_secs(2),
        |event| matches!(event, WorkerEvent::Operation(Ok(report)) if report.outcome == MutationOutcome::OutcomeUnknown),
    );
    recv_until(
        &handle.events,
        Duration::from_secs(2),
        |event| matches!(event, WorkerEvent::Hold(Some(hold)) if hold.is_reconciled()),
    );
    handle
        .commands
        .try_send(WorkerCommand::AcknowledgeHold)
        .unwrap();
    recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(event, WorkerEvent::HoldAcknowledged(Ok(())))
    });
    recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(event, WorkerEvent::Hold(None))
    });
    handle
        .commands
        .try_send(WorkerCommand::RequestDeviceOffer {
            device_id: DeviceId::new(1),
            action: DeviceAction::Block,
        })
        .unwrap();
    recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(event, WorkerEvent::Offer(Ok(_)))
    });
    assert_eq!(shared.mutation_calls.load(Ordering::SeqCst), 1);
    shutdown(&handle);
}

fn drain_app_events(handle: &WorkerHandle, app: &mut crate::ui::App) {
    loop {
        match handle.events.try_recv() {
            Ok(WorkerEvent::View(state)) => app.replace_state(state),
            Ok(WorkerEvent::Hold(hold)) => app.apply_hold(hold),
            Ok(WorkerEvent::Offer(result)) => app.apply_offer(result),
            Ok(WorkerEvent::Operation(result)) => app.apply_operation(result),
            Ok(WorkerEvent::HoldAcknowledged(result)) => app.apply_hold_ack(result),
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
        }
    }
}

#[test]
fn worker_and_app_flow_handles_offer_confirmation_and_reconciliation() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let shared = Shared::new();
    let handle = spawn_fake_worker(Arc::clone(&shared));
    let mut app = crate::ui::App::new();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !app.state().is_mutation_ready() {
        assert!(Instant::now() < deadline, "app never became ready");
        drain_app_events(&handle, &mut app);
        std::thread::sleep(Duration::from_millis(5));
    }
    let action = app.handle_key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE));
    let crate::ui::UiAction::RequestDeviceOffer { device_id, action } = action else {
        panic!("expected device offer request, got {action:?}");
    };
    handle
        .commands
        .try_send(WorkerCommand::RequestDeviceOffer { device_id, action })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while app.modal().is_none() {
        assert!(Instant::now() < deadline, "offer modal never opened");
        drain_app_events(&handle, &mut app);
        std::thread::sleep(Duration::from_millis(5));
    }
    app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    let crate::ui::UiAction::ConfirmOffer { offer_id } =
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
    else {
        panic!("expected confirmation action");
    };
    handle
        .commands
        .try_send(WorkerCommand::ConfirmOffer { offer_id })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while app.modal().is_none()
        || !app
            .modal()
            .is_some_and(|modal| matches!(modal, crate::ui::modal::Modal::Outcome(_)))
    {
        assert!(Instant::now() < deadline, "outcome modal never opened");
        drain_app_events(&handle, &mut app);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!app.operation_pending());
    assert!(app.hold().is_none());
    assert_eq!(shared.mutation_calls.load(Ordering::SeqCst), 1);
    shutdown(&handle);
}

#[test]
fn worker_skips_refresh_while_mutation_is_in_flight() {
    let shared = Shared::new();
    *shared.mutation_delay.lock().unwrap() = Some(Duration::from_millis(1500));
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
    shared.block_reads.store(true, Ordering::SeqCst);
    shared.send_event(BackendEvent::ExceptionMessage {
        context: "during mutation".to_owned(),
        object: "test".to_owned(),
        reason: "set dirty".to_owned(),
    });
    std::thread::sleep(Duration::from_millis(1200));
    handle
        .commands
        .try_send(WorkerCommand::RequestDeviceOffer {
            device_id: DeviceId::new(1),
            action: DeviceAction::Allow,
        })
        .unwrap();
    recv_until(&handle.events, Duration::from_millis(300), |event| {
        matches!(
            event,
            WorkerEvent::Offer(Err(EngineError::MutationInProgress))
        )
    });
    shared.block_reads.store(false, Ordering::SeqCst);
    shared.read_gate.notify_waiters();
    recv_until(
        &handle.events,
        Duration::from_secs(4),
        |event| matches!(event, WorkerEvent::Operation(Ok(report)) if report.outcome == MutationOutcome::ObservedApplied),
    );
    assert_eq!(shared.mutation_calls.load(Ordering::SeqCst), 1);
    shutdown(&handle);
}

#[test]
fn worker_keeps_dirty_state_when_signal_arrives_during_finish_refresh() {
    let shared = Shared::new();
    *shared.mutation_delay.lock().unwrap() = Some(Duration::from_millis(120));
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
    shared.block_reads.store(true, Ordering::SeqCst);
    let deadline = Instant::now() + Duration::from_secs(2);
    while shared.blocked_reads.load(Ordering::SeqCst) == 0 {
        assert!(
            Instant::now() < deadline,
            "finish refresh read did not start"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    shared.send_event(BackendEvent::ExceptionMessage {
        context: "during finish refresh".to_owned(),
        object: "test".to_owned(),
        reason: "invalidate".to_owned(),
    });
    std::thread::sleep(Duration::from_millis(80));
    shared.block_reads.store(false, Ordering::SeqCst);
    shared.read_gate.notify_waiters();

    let report = match recv_until(&handle.events, Duration::from_secs(3), |event| {
        matches!(event, WorkerEvent::Operation(_))
    }) {
        WorkerEvent::Operation(result) => result.unwrap(),
        _ => unreachable!(),
    };
    assert_eq!(report.outcome, MutationOutcome::Accepted);
    recv_until(&handle.events, Duration::from_secs(3), |event| {
        matches!(
            event,
            WorkerEvent::View(state)
                if state.is_mutation_ready()
                    && state.device(DeviceId::new(1))
                        .and_then(|device| device.target)
                        .is_some_and(|target| target.as_str() == "block")
        )
    });
    assert_eq!(shared.mutation_calls.load(Ordering::SeqCst), 1);
    shutdown(&handle);
}

#[test]
fn worker_retries_when_finish_refresh_fails_without_disconnect() {
    let shared = Shared::new();
    *shared.mutation_delay.lock().unwrap() = Some(Duration::from_millis(120));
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
    shared.block_reads.store(true, Ordering::SeqCst);
    let deadline = Instant::now() + Duration::from_secs(2);
    while shared.blocked_reads.load(Ordering::SeqCst) == 0 {
        assert!(
            Instant::now() < deadline,
            "finish refresh read did not start"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    *shared.devices_error.lock().unwrap() =
        Some(BackendError::PermissionDenied("finish refresh".to_owned()));
    shared.block_reads.store(false, Ordering::SeqCst);
    shared.read_gate.notify_waiters();
    let report = match recv_until(&handle.events, Duration::from_secs(3), |event| {
        matches!(event, WorkerEvent::Operation(_))
    }) {
        WorkerEvent::Operation(result) => result.unwrap(),
        _ => unreachable!(),
    };
    assert_eq!(report.outcome, MutationOutcome::Accepted);
    *shared.devices_error.lock().unwrap() = None;
    recv_until(&handle.events, Duration::from_secs(3), |event| {
        matches!(
            event,
            WorkerEvent::View(state)
                if state.is_mutation_ready()
                    && state.device(DeviceId::new(1))
                        .and_then(|device| device.target)
                        .is_some_and(|target| target.as_str() == "block")
        )
    });
    assert_eq!(shared.mutation_calls.load(Ordering::SeqCst), 1);
    shutdown(&handle);
}

fn flood_exception_events(shared: &Shared, count: u64) {
    for index in 0..count {
        shared.send_event(BackendEvent::ExceptionMessage {
            context: "stress".to_owned(),
            object: format!("event-{index}"),
            reason: "burst".to_owned(),
        });
    }
}

fn latest_sequence(state: &crate::domain::state::ReadOnlyState) -> u64 {
    state
        .events()
        .back()
        .map(|event| event.sequence)
        .unwrap_or(0)
}

#[test]
fn stress_signal_flood_keeps_history_bounded_and_invalidates_offer() {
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
    let total = 5000_u64;
    flood_exception_events(&shared, total);
    let deadline = Instant::now() + Duration::from_secs(5);
    while shared.stream_delivered.load(Ordering::SeqCst) < total as usize {
        assert!(Instant::now() < deadline, "worker did not consume burst");
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(100));
    let mut views = 0_usize;
    let state = recv_until(&handle.events, Duration::from_secs(10), |event| {
        if let WorkerEvent::View(state) = event {
            views += 1;
            latest_sequence(state) >= total
        } else {
            false
        }
    });
    let WorkerEvent::View(state) = state else {
        unreachable!()
    };
    assert!(
        views < 300,
        "view coalescing failed: {views} views for {total} events"
    );
    assert_eq!(state.events().len(), EVENT_HISTORY_CAPACITY);
    assert_eq!(
        state.events_dropped(),
        total - EVENT_HISTORY_CAPACITY as u64
    );
    assert!(state.snapshot_revision() > offer.snapshot_revision);
    let stale_revision = state.snapshot_revision();

    handle
        .commands
        .try_send(WorkerCommand::ConfirmOffer {
            offer_id: offer.offer.id(),
        })
        .unwrap();
    let rejected = recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(event, WorkerEvent::Operation(Err(_)))
    });
    assert!(matches!(
        rejected,
        WorkerEvent::Operation(Err(EngineError::OfferNotFound))
    ));
    assert_eq!(shared.mutation_calls.load(Ordering::SeqCst), 0);

    handle.commands.try_send(WorkerCommand::Refresh).unwrap();
    let recovered = recv_until(&handle.events, Duration::from_secs(3), |event| {
        matches!(
            event,
            WorkerEvent::View(state)
                if state.is_mutation_ready()
                    && state.snapshot_revision() > stale_revision
                    && latest_sequence(state) >= total
        )
    });
    let WorkerEvent::View(recovered) = recovered else {
        unreachable!()
    };
    assert_eq!(recovered.events().len(), EVENT_HISTORY_CAPACITY);
    assert_eq!(
        recovered.events_dropped(),
        total - EVENT_HISTORY_CAPACITY as u64
    );
    shutdown(&handle);
}

#[test]
fn stress_signal_burst_during_finish_refresh_keeps_dirty_latest_state() {
    let shared = Shared::new();
    *shared.mutation_delay.lock().unwrap() = Some(Duration::from_millis(120));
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
    shared.block_reads.store(true, Ordering::SeqCst);
    let deadline = Instant::now() + Duration::from_secs(2);
    while shared.blocked_reads.load(Ordering::SeqCst) == 0 {
        assert!(
            Instant::now() < deadline,
            "finish refresh read did not start"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let total = 1500_u64;
    flood_exception_events(&shared, total);
    std::thread::sleep(Duration::from_millis(150));
    shared.block_reads.store(false, Ordering::SeqCst);
    shared.read_gate.notify_waiters();
    let report = match recv_until(&handle.events, Duration::from_secs(4), |event| {
        matches!(event, WorkerEvent::Operation(_))
    }) {
        WorkerEvent::Operation(result) => result.unwrap(),
        _ => unreachable!(),
    };
    assert_eq!(report.outcome, MutationOutcome::Accepted);
    let fresh = recv_until(&handle.events, Duration::from_secs(4), |event| {
        matches!(
            event,
            WorkerEvent::View(state)
                if state.is_mutation_ready()
                    && latest_sequence(state) >= total
                    && state.device(DeviceId::new(1))
                        .and_then(|device| device.target)
                        .is_some_and(|target| target.as_str() == "block")
        )
    });
    let WorkerEvent::View(fresh) = fresh else {
        unreachable!()
    };
    assert_eq!(fresh.events().len(), EVENT_HISTORY_CAPACITY);
    assert_eq!(
        fresh.events_dropped(),
        total - EVENT_HISTORY_CAPACITY as u64
    );
    assert_eq!(shared.mutation_calls.load(Ordering::SeqCst), 1);
    shutdown(&handle);
}

#[test]
fn stress_signal_flood_then_owner_loss_reconnects_fresh() {
    let shared = Shared::new();
    let handle = spawn_fake_worker(Arc::clone(&shared));
    recv_until(&handle.events, Duration::from_secs(2), is_ready_view);
    let total = 1000_u64;
    flood_exception_events(&shared, total);
    shared.send_event(BackendEvent::ServiceOwnerChanged {
        has_owner: false,
        owner: None,
    });
    recv_until(&handle.events, Duration::from_secs(3), |event| {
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
    recv_until(&handle.events, Duration::from_secs(3), |event| {
        matches!(event, WorkerEvent::Offer(Err(_)))
    });
    let ready = recv_until(&handle.events, Duration::from_secs(5), |event| {
        is_ready_view(event) && shared.connector_calls.load(Ordering::SeqCst) >= 2
    });
    let WorkerEvent::View(ready) = ready else {
        unreachable!()
    };
    assert!(ready.is_mutation_ready());
    assert!(latest_sequence(&ready) >= total);
    assert!(ready.events().len() <= EVENT_HISTORY_CAPACITY);
    handle
        .commands
        .try_send(WorkerCommand::RequestDeviceOffer {
            device_id: DeviceId::new(1),
            action: DeviceAction::Block,
        })
        .unwrap();
    recv_until(&handle.events, Duration::from_secs(3), |event| {
        matches!(event, WorkerEvent::Offer(Ok(_)))
    });
    assert_eq!(shared.mutation_calls.load(Ordering::SeqCst), 0);
    shutdown(&handle);
}

#[test]
fn worker_daemon_loss_during_mutation_reconnects_and_requires_hold_ack() {
    let shared = Shared::new();
    *shared.mutation_result.lock().unwrap() = Some(MutationCallResult::OutcomeUnknown(
        crate::domain::backend::MutationUncertainty::ConnectionLostAfterDispatch(
            "daemon connection lost during mutation".to_owned(),
        ),
    ));
    *shared.mutation_delay.lock().unwrap() = Some(Duration::from_millis(120));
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
    *shared.devices_error.lock().unwrap() =
        Some(BackendError::Unavailable("daemon lost".to_owned()));
    shared.send_event(BackendEvent::ServiceOwnerChanged {
        has_owner: false,
        owner: None,
    });
    let report = match recv_until(&handle.events, Duration::from_secs(3), |event| {
        matches!(event, WorkerEvent::Operation(_))
    }) {
        WorkerEvent::Operation(result) => result.unwrap(),
        _ => unreachable!(),
    };
    assert_eq!(report.outcome, MutationOutcome::OutcomeUnknown);
    assert!(report.hold_active);
    assert!(!report.hold_reconciled);
    recv_until(
        &handle.events,
        Duration::from_secs(2),
        |event| matches!(event, WorkerEvent::Hold(Some(hold)) if !hold.is_reconciled()),
    );
    *shared.devices_error.lock().unwrap() = None;
    recv_until(&handle.events, Duration::from_secs(5), |event| {
        is_ready_view(event) && shared.connector_calls.load(Ordering::SeqCst) >= 2
    });
    recv_until(
        &handle.events,
        Duration::from_secs(3),
        |event| matches!(event, WorkerEvent::Hold(Some(hold)) if hold.is_reconciled()),
    );
    assert_eq!(shared.mutation_calls.load(Ordering::SeqCst), 1);
    handle
        .commands
        .try_send(WorkerCommand::RequestDeviceOffer {
            device_id: DeviceId::new(1),
            action: DeviceAction::Block,
        })
        .unwrap();
    recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(
            event,
            WorkerEvent::Offer(Err(EngineError::Guard(
                crate::domain::action_guard::GuardError::MutationHoldActive
            )))
        )
    });
    handle
        .commands
        .try_send(WorkerCommand::AcknowledgeHold)
        .unwrap();
    recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(event, WorkerEvent::HoldAcknowledged(Ok(())))
    });
    recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(event, WorkerEvent::Hold(None))
    });
    handle
        .commands
        .try_send(WorkerCommand::RequestDeviceOffer {
            device_id: DeviceId::new(1),
            action: DeviceAction::Block,
        })
        .unwrap();
    recv_until(&handle.events, Duration::from_secs(2), |event| {
        matches!(event, WorkerEvent::Offer(Ok(_)))
    });
    assert_eq!(shared.mutation_calls.load(Ordering::SeqCst), 1);
    shutdown(&handle);
}
