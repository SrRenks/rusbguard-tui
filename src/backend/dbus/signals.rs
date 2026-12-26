use futures_util::StreamExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::mpsc::{self, error::TrySendError};
use zbus::Connection;
use zbus::fdo::DBusProxy;

use crate::domain::backend::{BackendEvent, DeviceEventKind};
use crate::domain::device::AuthorizationTarget;
use crate::domain::identity::{DeviceId, RuleId};

use super::{
    DevicePolicyAppliedArgs, DevicePolicyChangedArgs, DevicePresenceChangedArgs, ReadySender,
    SERVICE_NAME, UsbGuardDevicesProxy, UsbGuardRootProxy, zbus_timeout,
};

#[derive(Clone)]
pub(super) struct EventSender {
    sender: mpsc::Sender<BackendEvent>,
    dropped: Arc<AtomicU64>,
}

impl EventSender {
    pub(super) fn new(sender: mpsc::Sender<BackendEvent>, dropped: Arc<AtomicU64>) -> Self {
        Self { sender, dropped }
    }

    async fn send(&self, event: BackendEvent) -> Result<(), ()> {
        if matches!(event, BackendEvent::SubscriptionLost { .. }) {
            return self.sender.send(event).await.map_err(|_| ());
        }
        match self.sender.try_send(event) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
            Err(TrySendError::Closed(_)) => Err(()),
        }
    }
}

pub(super) async fn run_device_presence_signals(
    connection: Connection,
    events: EventSender,
    ready: ReadySender,
) {
    let proxy = match zbus_timeout(UsbGuardDevicesProxy::new(&connection)).await {
        Ok(proxy) => proxy,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let mut stream = match zbus_timeout(proxy.receive_device_presence_changed()).await {
        Ok(stream) => stream,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(())).is_err() {
        return;
    }
    while let Some(signal) = stream.next().await {
        match signal
            .args()
            .map_err(|error| error.to_string())
            .and_then(|args| decode_presence(&args))
        {
            Ok(event) => {
                if events.send(event).await.is_err() {
                    return;
                }
            }
            Err(detail) => {
                if events
                    .send(BackendEvent::ProtocolError {
                        stream: "DevicePresenceChanged".to_owned(),
                        detail,
                    })
                    .await
                    .is_err()
                {
                    return;
                }
            }
        }
    }
    let _ = events
        .send(BackendEvent::SubscriptionLost {
            stream: "DevicePresenceChanged".to_owned(),
            detail: "signal stream ended".to_owned(),
        })
        .await;
}

fn decode_presence(args: &DevicePresenceChangedArgs<'_>) -> Result<BackendEvent, String> {
    let event = match args.event {
        0 => DeviceEventKind::Present,
        1 => DeviceEventKind::Insert,
        2 => DeviceEventKind::Update,
        3 => DeviceEventKind::Remove,
        other => return Err(format!("unknown presence event number {other}")),
    };
    let target = AuthorizationTarget::from_number(args.target)
        .ok_or_else(|| format!("unknown authorization target number {}", args.target))?;
    Ok(BackendEvent::DevicePresenceChanged {
        id: DeviceId::new(args.id),
        event,
        target,
        device_rule: args.device_rule.clone(),
        attributes: args.attributes.clone().into_iter().collect(),
    })
}

fn decode_policy_changed(args: &DevicePolicyChangedArgs<'_>) -> Result<BackendEvent, String> {
    let target_old = AuthorizationTarget::from_number(args.target_old)
        .ok_or_else(|| format!("unknown old target number {}", args.target_old))?;
    let target_new = AuthorizationTarget::from_number(args.target_new)
        .ok_or_else(|| format!("unknown new target number {}", args.target_new))?;
    Ok(BackendEvent::DevicePolicyChanged {
        id: DeviceId::new(args.id),
        target_old,
        target_new,
        device_rule: args.device_rule.clone(),
        rule_id: RuleId::new(args.rule_id),
        attributes: args.attributes.clone().into_iter().collect(),
    })
}

fn decode_policy_applied(args: &DevicePolicyAppliedArgs<'_>) -> Result<BackendEvent, String> {
    let target_new = AuthorizationTarget::from_number(args.target_new)
        .ok_or_else(|| format!("unknown target number {}", args.target_new))?;
    Ok(BackendEvent::DevicePolicyApplied {
        id: DeviceId::new(args.id),
        target_new,
        device_rule: args.device_rule.clone(),
        rule_id: RuleId::new(args.rule_id),
        attributes: args.attributes.clone().into_iter().collect(),
    })
}

pub(super) async fn run_device_policy_changed_signals(
    connection: Connection,
    events: EventSender,
    ready: ReadySender,
) {
    let proxy = match zbus_timeout(UsbGuardDevicesProxy::new(&connection)).await {
        Ok(proxy) => proxy,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let mut stream = match zbus_timeout(proxy.receive_device_policy_changed()).await {
        Ok(stream) => stream,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(())).is_err() {
        return;
    }
    while let Some(signal) = stream.next().await {
        let event = signal
            .args()
            .map_err(|error| error.to_string())
            .and_then(|args| decode_policy_changed(&args));
        match event {
            Ok(event) => {
                if events.send(event).await.is_err() {
                    return;
                }
            }
            Err(detail) => {
                if events
                    .send(BackendEvent::ProtocolError {
                        stream: "DevicePolicyChanged".to_owned(),
                        detail,
                    })
                    .await
                    .is_err()
                {
                    return;
                }
            }
        }
    }
    let _ = events
        .send(BackendEvent::SubscriptionLost {
            stream: "DevicePolicyChanged".to_owned(),
            detail: "signal stream ended".to_owned(),
        })
        .await;
}

pub(super) async fn run_device_policy_applied_signals(
    connection: Connection,
    events: EventSender,
    ready: ReadySender,
) {
    let proxy = match zbus_timeout(UsbGuardDevicesProxy::new(&connection)).await {
        Ok(proxy) => proxy,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let mut stream = match zbus_timeout(proxy.receive_device_policy_applied()).await {
        Ok(stream) => stream,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(())).is_err() {
        return;
    }
    while let Some(signal) = stream.next().await {
        let event = signal
            .args()
            .map_err(|error| error.to_string())
            .and_then(|args| decode_policy_applied(&args));
        match event {
            Ok(event) => {
                if events.send(event).await.is_err() {
                    return;
                }
            }
            Err(detail) => {
                if events
                    .send(BackendEvent::ProtocolError {
                        stream: "DevicePolicyApplied".to_owned(),
                        detail,
                    })
                    .await
                    .is_err()
                {
                    return;
                }
            }
        }
    }
    let _ = events
        .send(BackendEvent::SubscriptionLost {
            stream: "DevicePolicyApplied".to_owned(),
            detail: "signal stream ended".to_owned(),
        })
        .await;
}

pub(super) async fn run_exception_signals(
    connection: Connection,
    events: EventSender,
    ready: ReadySender,
) {
    let proxy = match zbus_timeout(UsbGuardRootProxy::new(&connection)).await {
        Ok(proxy) => proxy,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let mut stream = match zbus_timeout(proxy.receive_exception_message()).await {
        Ok(stream) => stream,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(())).is_err() {
        return;
    }
    while let Some(signal) = stream.next().await {
        match signal.args() {
            Ok(args) => {
                if events
                    .send(BackendEvent::ExceptionMessage {
                        context: args.context,
                        object: args.object,
                        reason: args.reason,
                    })
                    .await
                    .is_err()
                {
                    return;
                }
            }
            Err(error) => {
                if events
                    .send(BackendEvent::ProtocolError {
                        stream: "ExceptionMessage".to_owned(),
                        detail: error.to_string(),
                    })
                    .await
                    .is_err()
                {
                    return;
                }
            }
        }
    }
    let _ = events
        .send(BackendEvent::SubscriptionLost {
            stream: "ExceptionMessage".to_owned(),
            detail: "signal stream ended".to_owned(),
        })
        .await;
}

pub(super) async fn run_parameter_signals(
    connection: Connection,
    events: EventSender,
    ready: ReadySender,
) {
    let proxy = match zbus_timeout(UsbGuardRootProxy::new(&connection)).await {
        Ok(proxy) => proxy,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let mut stream = match zbus_timeout(proxy.receive_property_parameter_changed()).await {
        Ok(stream) => stream,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(())).is_err() {
        return;
    }
    while let Some(signal) = stream.next().await {
        match signal.args() {
            Ok(args) => {
                if events
                    .send(BackendEvent::PropertyParameterChanged {
                        name: args.name,
                        value_old: args.value_old,
                        value_new: args.value_new,
                    })
                    .await
                    .is_err()
                {
                    return;
                }
            }
            Err(error) => {
                if events
                    .send(BackendEvent::ProtocolError {
                        stream: "PropertyParameterChanged".to_owned(),
                        detail: error.to_string(),
                    })
                    .await
                    .is_err()
                {
                    return;
                }
            }
        }
    }
    let _ = events
        .send(BackendEvent::SubscriptionLost {
            stream: "PropertyParameterChanged".to_owned(),
            detail: "signal stream ended".to_owned(),
        })
        .await;
}

pub(super) async fn run_service_owner_signals(
    connection: Connection,
    events: EventSender,
    ready: ReadySender,
) {
    let proxy = match zbus_timeout(DBusProxy::new(&connection)).await {
        Ok(proxy) => proxy,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let mut stream = match zbus_timeout(proxy.receive_name_owner_changed()).await {
        Ok(stream) => stream,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(())).is_err() {
        return;
    }
    while let Some(signal) = stream.next().await {
        match signal.args() {
            Ok(args) => {
                if args.name().as_str() != SERVICE_NAME {
                    continue;
                }
                let owner = args.new_owner().as_ref().map(ToString::to_string);
                let has_owner = owner.is_some();
                if events
                    .send(BackendEvent::ServiceOwnerChanged { has_owner, owner })
                    .await
                    .is_err()
                {
                    return;
                }
            }
            Err(error) => {
                if events
                    .send(BackendEvent::ProtocolError {
                        stream: "NameOwnerChanged".to_owned(),
                        detail: error.to_string(),
                    })
                    .await
                    .is_err()
                {
                    return;
                }
            }
        }
    }
    let _ = events
        .send(BackendEvent::SubscriptionLost {
            stream: "NameOwnerChanged".to_owned(),
            detail: "signal stream ended".to_owned(),
        })
        .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bounded_signal_sender_drops_regular_events_and_counts_them() {
        let (sender, mut receiver) = mpsc::channel(1);
        let dropped = Arc::new(AtomicU64::new(0));
        let events = EventSender::new(sender, Arc::clone(&dropped));
        events
            .send(BackendEvent::ExceptionMessage {
                context: "test".to_owned(),
                object: "one".to_owned(),
                reason: "queued".to_owned(),
            })
            .await
            .unwrap();
        events
            .send(BackendEvent::ExceptionMessage {
                context: "test".to_owned(),
                object: "two".to_owned(),
                reason: "dropped".to_owned(),
            })
            .await
            .unwrap();
        assert_eq!(dropped.load(Ordering::Relaxed), 1);
        assert!(receiver.recv().await.is_some());
        events
            .send(BackendEvent::SubscriptionLost {
                stream: "test".to_owned(),
                detail: "ended".to_owned(),
            })
            .await
            .unwrap();
        assert!(matches!(
            receiver.recv().await,
            Some(BackendEvent::SubscriptionLost { .. })
        ));
    }
}

#[tokio::test]
async fn stress_signal_sender_stays_bounded_under_large_burst() {
    let (sender, mut receiver) = mpsc::channel(128);
    let dropped = Arc::new(AtomicU64::new(0));
    let events = EventSender::new(sender, Arc::clone(&dropped));
    let total = 5000_u64;
    for index in 0..total {
        events
            .send(BackendEvent::ExceptionMessage {
                context: "stress".to_owned(),
                object: format!("event-{index}"),
                reason: "burst".to_owned(),
            })
            .await
            .unwrap();
    }
    assert_eq!(
        dropped.load(Ordering::Relaxed),
        total - 128,
        "bounded queue must count every dropped burst event"
    );
    let mut received = 0_usize;
    while receiver.try_recv().is_ok() {
        received += 1;
    }
    assert_eq!(received, 128);
    events
        .send(BackendEvent::SubscriptionLost {
            stream: "stress".to_owned(),
            detail: "ended".to_owned(),
        })
        .await
        .unwrap();
    assert!(matches!(
        receiver.recv().await,
        Some(BackendEvent::SubscriptionLost { .. })
    ));
}
