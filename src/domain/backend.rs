use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;

use futures_util::Stream;

use crate::domain::device::AuthorizationTarget;
use crate::domain::error::BackendError;
use crate::domain::identity::{DeviceId, RuleId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawDevice {
    pub id: DeviceId,
    pub rule: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawRule {
    pub id: RuleId,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceQuery {
    /// `listDevices("match")`.
    All,
    /// A target-rewritten selector query used only for conservative reject
    /// candidate discovery. USBGuard evaluates the selector; this crate does
    /// not evaluate matching.
    MatchSelector(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceEventKind {
    Present,
    Insert,
    Update,
    Remove,
}

#[derive(Clone, PartialEq, Eq)]
pub enum BackendEvent {
    DevicePresenceChanged {
        id: DeviceId,
        event: DeviceEventKind,
        target: AuthorizationTarget,
        device_rule: String,
        attributes: BTreeMap<String, String>,
    },
    DevicePolicyChanged {
        id: DeviceId,
        target_old: AuthorizationTarget,
        target_new: AuthorizationTarget,
        device_rule: String,
        rule_id: RuleId,
        attributes: BTreeMap<String, String>,
    },
    DevicePolicyApplied {
        id: DeviceId,
        target_new: AuthorizationTarget,
        device_rule: String,
        rule_id: RuleId,
        attributes: BTreeMap<String, String>,
    },
    ExceptionMessage {
        context: String,
        object: String,
        reason: String,
    },
    PropertyParameterChanged {
        name: String,
        value_old: String,
        value_new: String,
    },
    SubscriptionLost {
        stream: String,
        detail: String,
    },
    ProtocolError {
        stream: String,
        detail: String,
    },
}

impl fmt::Debug for BackendEvent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let variant = match self {
            Self::DevicePresenceChanged { .. } => "DevicePresenceChanged",
            Self::DevicePolicyChanged { .. } => "DevicePolicyChanged",
            Self::DevicePolicyApplied { .. } => "DevicePolicyApplied",
            Self::ExceptionMessage { .. } => "ExceptionMessage",
            Self::PropertyParameterChanged { .. } => "PropertyParameterChanged",
            Self::SubscriptionLost { .. } => "SubscriptionLost",
            Self::ProtocolError { .. } => "ProtocolError",
        };
        write!(formatter, "BackendEvent::{variant}")
    }
}

pub type BackendEventStream = Pin<Box<dyn Stream<Item = BackendEvent> + Send + 'static>>;

/// The complete Phase 1 backend contract. It deliberately contains no
/// device-policy, rule-append or rule-remove operation.
///
/// The trait is statically dispatched so its async methods remain
/// object-unsafe without adding an async-trait dependency.
pub trait UsbGuardBackend: Send + Sync {
    fn list_devices(
        &self,
        query: &DeviceQuery,
    ) -> impl Future<Output = Result<Vec<RawDevice>, BackendError>> + Send;

    fn list_rules(
        &self,
        label: &str,
    ) -> impl Future<Output = Result<Vec<RawRule>, BackendError>> + Send;

    fn get_parameter(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<String, BackendError>> + Send;

    fn subscribe_events(&self) -> Result<BackendEventStream, BackendError>;
}
