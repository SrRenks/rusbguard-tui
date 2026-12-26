use futures_util::StreamExt;
use tokio::sync::mpsc;
use zbus::Connection;

use crate::domain::backend::{BackendEvent, DeviceEventKind};
use crate::domain::device::AuthorizationTarget;
use crate::domain::identity::{DeviceId, RuleId};

use super::{
    DevicePolicyAppliedArgs, DevicePolicyChangedArgs, DevicePresenceChangedArgs, ReadySender,
    UsbGuardDevicesProxy, UsbGuardRootProxy, zbus_timeout,
};

pub(super) async fn run_device_presence_signals(
    connection: Connection,
    events: mpsc::Sender<BackendEvent>,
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
    events: mpsc::Sender<BackendEvent>,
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
    events: mpsc::Sender<BackendEvent>,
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
    events: mpsc::Sender<BackendEvent>,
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
    events: mpsc::Sender<BackendEvent>,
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
