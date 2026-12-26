use std::future::{Future, pending};
use std::pin::Pin;
use std::time::Instant;

use futures_util::StreamExt;
use tokio::sync::mpsc::Receiver as CommandReceiver;

use crate::domain::action_guard::{MutationHold, OfferId};
use crate::domain::backend::{BackendEvent, UsbGuardBackend, UsbGuardMutationBackend};
use crate::domain::engine::{Engine, EngineError, OperationReport};

use super::{EventSink, RECONCILE, TICK, WorkerCommand, WorkerEvent};

type ConfirmFuture<'a> = Pin<Box<dyn Future<Output = Result<OperationReport, EngineError>> + 'a>>;

enum LoopEvent {
    MutationDone(Result<OperationReport, EngineError>),
    Stream(Option<BackendEvent>),
    Command(Option<WorkerCommand>),
    Tick,
}

pub(super) struct SessionExit {
    pub(super) reason: String,
    pub(super) shutdown: bool,
    pub(super) verified: bool,
}

impl SessionExit {
    fn reconnect(reason: impl Into<String>, verified: bool) -> Self {
        Self {
            reason: reason.into(),
            shutdown: false,
            verified,
        }
    }

    fn shutdown(verified: bool) -> Self {
        Self {
            reason: "shutdown".to_owned(),
            shutdown: true,
            verified,
        }
    }
}

pub(super) async fn run_connected<B>(
    backend: B,
    engine: &Engine,
    commands: &mut CommandReceiver<WorkerCommand>,
    sink: &mut EventSink,
) -> SessionExit
where
    B: UsbGuardBackend + UsbGuardMutationBackend,
{
    let mut stream = Some(match backend.subscribe_events() {
        Ok(stream) => stream,
        Err(error) => return SessionExit::reconnect(error.to_string(), false),
    });
    let refresh = engine.refresh(&backend).await;
    if let Some(reason) = refresh.fatal {
        return SessionExit::reconnect(reason, false);
    }
    if !sink.send_view(&engine.state()) {
        return SessionExit::shutdown(false);
    }
    let mut last_hold: Option<MutationHold> = None;
    if !emit_hold(engine, sink, &mut last_hold) {
        return SessionExit::shutdown(false);
    }

    let mut dirty = false;
    let mut last_refresh = Instant::now();
    let mut tick = tokio::time::interval(TICK);
    tick.tick().await;
    let mut in_flight: Option<ConfirmFuture<'_>> = None;
    let mut start_confirm: Option<OfferId> = None;
    let mut shutdown_requested = false;
    let mut reconnect_reason: Option<String> = None;
    let mut delivery_lost = false;

    loop {
        let dropped = backend.take_dropped_signal_count();
        if dropped > 0 {
            engine.record_event(BackendEvent::SignalGap { dropped });
            if !sink.send_view(&engine.state()) {
                delivery_lost = true;
            }
            dirty = true;
        }
        if in_flight.is_none()
            && let Some(offer_id) = start_confirm.take()
        {
            if !shutdown_requested && reconnect_reason.is_none() && !delivery_lost {
                in_flight = Some(Box::pin(engine.confirm_offer(&backend, offer_id)));
            } else if !delivery_lost {
                let result = Err(EngineError::Guard(
                    crate::domain::action_guard::GuardError::StateNotReady,
                ));
                if !sink.send_event(&engine.state(), WorkerEvent::Operation(result)) {
                    delivery_lost = true;
                }
                if !emit_hold(engine, sink, &mut last_hold) {
                    delivery_lost = true;
                }
            }
        }
        if delivery_lost && in_flight.is_none() {
            return SessionExit::shutdown(true);
        }
        if shutdown_requested && in_flight.is_none() {
            return SessionExit::shutdown(true);
        }
        if reconnect_reason.is_some() && in_flight.is_none() {
            return SessionExit::reconnect(reconnect_reason.take().expect("checked above"), true);
        }
        if !delivery_lost && !sink.flush_view(&engine.state()) {
            delivery_lost = true;
            if in_flight.is_none() {
                return SessionExit::shutdown(true);
            }
        }

        let loop_event = {
            let has_in_flight = in_flight.is_some();
            let next_event = async {
                match stream.as_mut() {
                    Some(stream) => stream.next().await,
                    None => pending::<Option<BackendEvent>>().await,
                }
            };
            let next_mutation = async {
                match in_flight.as_mut() {
                    Some(future) => future.as_mut().await,
                    None => pending::<Result<OperationReport, EngineError>>().await,
                }
            };
            tokio::select! {
                result = next_mutation, if has_in_flight => LoopEvent::MutationDone(result),
                event = next_event => LoopEvent::Stream(event),
                command = commands.recv() => LoopEvent::Command(command),
                _ = tick.tick() => LoopEvent::Tick,
            }
        };

        match loop_event {
            LoopEvent::MutationDone(result) => {
                in_flight = None;
                let state = engine.state();
                let settled = result.is_ok() && state.is_mutation_ready();
                if !sink.send_view(&state) {
                    delivery_lost = true;
                }
                if !sink.send_event(&state, WorkerEvent::Operation(result)) {
                    delivery_lost = true;
                }
                if !emit_hold(engine, sink, &mut last_hold) {
                    delivery_lost = true;
                }
                if delivery_lost || shutdown_requested {
                    return SessionExit::shutdown(true);
                }
                if let Some(reason) = reconnect_reason.take() {
                    return SessionExit::reconnect(reason, true);
                }
                if let Some(reason) = engine.last_connection_failure() {
                    return SessionExit::reconnect(reason, true);
                }
                dirty = !settled;
                if settled {
                    last_refresh = Instant::now();
                }
            }
            LoopEvent::Stream(event) => match event {
                Some(event) => {
                    let owner_changed = matches!(event, BackendEvent::ServiceOwnerChanged { .. });
                    let lost = matches!(event, BackendEvent::SubscriptionLost { .. });
                    engine.record_event(event);
                    if !sink.send_view(&engine.state()) {
                        delivery_lost = true;
                    }
                    if owner_changed || lost {
                        reconnect_reason.get_or_insert_with(|| {
                            "service owner or subscription changed".to_owned()
                        });
                        stream = None;
                    }
                    dirty = true;
                }
                None => {
                    stream = None;
                    reconnect_reason.get_or_insert_with(|| "D-Bus event stream ended".to_owned());
                }
            },
            LoopEvent::Command(command) => match command {
                Some(WorkerCommand::Shutdown) | None => {
                    shutdown_requested = true;
                }
                Some(WorkerCommand::Refresh) => {
                    if !shutdown_requested && reconnect_reason.is_none() {
                        if in_flight.is_some() {
                            dirty = true;
                        } else {
                            let refresh = engine.refresh(&backend).await;
                            if !sink.send_view(&engine.state()) {
                                delivery_lost = true;
                            }
                            if let Some(reason) = refresh.fatal {
                                reconnect_reason.get_or_insert(reason);
                            }
                            if !emit_hold(engine, sink, &mut last_hold) {
                                delivery_lost = true;
                            }
                            dirty = false;
                            last_refresh = Instant::now();
                        }
                    }
                }
                Some(WorkerCommand::RequestDeviceOffer { device_id, action }) => {
                    if in_flight.is_some() || shutdown_requested || reconnect_reason.is_some() {
                        if !sink.send_event(
                            &engine.state(),
                            WorkerEvent::Offer(Err(EngineError::MutationInProgress)),
                        ) {
                            delivery_lost = true;
                        }
                    } else {
                        let result = engine
                            .request_device_offer(&backend, device_id, action)
                            .await;
                        if !sink.send_view(&engine.state())
                            || !sink.send_event(&engine.state(), WorkerEvent::Offer(result))
                        {
                            delivery_lost = true;
                        }
                        if let Some(reason) = engine.last_connection_failure() {
                            reconnect_reason.get_or_insert(reason);
                        }
                        if !emit_hold(engine, sink, &mut last_hold) {
                            delivery_lost = true;
                        }
                        dirty = false;
                        last_refresh = Instant::now();
                    }
                }
                Some(WorkerCommand::RequestRuleRemovalOffer { rule_id }) => {
                    if in_flight.is_some() || shutdown_requested || reconnect_reason.is_some() {
                        if !sink.send_event(
                            &engine.state(),
                            WorkerEvent::Offer(Err(EngineError::MutationInProgress)),
                        ) {
                            delivery_lost = true;
                        }
                    } else {
                        let result = engine.request_rule_removal_offer(&backend, rule_id).await;
                        if !sink.send_view(&engine.state())
                            || !sink.send_event(&engine.state(), WorkerEvent::Offer(result))
                        {
                            delivery_lost = true;
                        }
                        if let Some(reason) = engine.last_connection_failure() {
                            reconnect_reason.get_or_insert(reason);
                        }
                        if !emit_hold(engine, sink, &mut last_hold) {
                            delivery_lost = true;
                        }
                        dirty = false;
                        last_refresh = Instant::now();
                    }
                }
                Some(WorkerCommand::ConfirmOffer { offer_id }) => {
                    if in_flight.is_some()
                        || shutdown_requested
                        || reconnect_reason.is_some()
                        || delivery_lost
                    {
                        if !sink.send_event(
                            &engine.state(),
                            WorkerEvent::Operation(Err(EngineError::MutationInProgress)),
                        ) {
                            delivery_lost = true;
                        }
                    } else {
                        start_confirm = Some(offer_id);
                    }
                }
                Some(WorkerCommand::AcknowledgeHold) => {
                    let result = if in_flight.is_some() {
                        Err(EngineError::MutationInProgress)
                    } else {
                        engine.acknowledge_hold()
                    };
                    let acknowledged = result.is_ok();
                    if !sink.send_event(&engine.state(), WorkerEvent::HoldAcknowledged(result)) {
                        delivery_lost = true;
                    }
                    if acknowledged
                        && in_flight.is_none()
                        && !emit_hold(engine, sink, &mut last_hold)
                    {
                        delivery_lost = true;
                    }
                }
            },
            LoopEvent::Tick => {
                if !shutdown_requested
                    && reconnect_reason.is_none()
                    && in_flight.is_none()
                    && (dirty || last_refresh.elapsed() >= RECONCILE)
                {
                    let refresh = engine.refresh(&backend).await;
                    if !sink.send_view(&engine.state()) {
                        delivery_lost = true;
                    }
                    if let Some(reason) = refresh.fatal {
                        reconnect_reason.get_or_insert(reason);
                    }
                    if !emit_hold(engine, sink, &mut last_hold) {
                        delivery_lost = true;
                    }
                    dirty = false;
                    last_refresh = Instant::now();
                } else if !delivery_lost && !sink.flush_view(&engine.state()) {
                    delivery_lost = true;
                }
            }
        }
    }
}

fn emit_hold(engine: &Engine, sink: &mut EventSink, last: &mut Option<MutationHold>) -> bool {
    let hold = engine.hold();
    if hold == *last {
        return true;
    }
    *last = hold.clone();
    sink.send_event(&engine.state(), WorkerEvent::Hold(hold))
}
