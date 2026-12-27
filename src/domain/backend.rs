use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;

use futures_util::Stream;

use crate::domain::action_guard::{MutationOutcome, VerifiedDeviceTarget, VerifiedRuleTarget};
use crate::domain::device::AuthorizationTarget;
use crate::domain::error::BackendError;
use crate::domain::identity::{DeviceId, RuleId};
use crate::domain::metadata::DeviceMetadata;

#[derive(Clone, PartialEq, Eq)]
pub struct RawDevice {
    pub id: DeviceId,
    pub rule: String,
    /// Optional display-only metadata from a read-only enrichment source.
    pub metadata: Option<DeviceMetadata>,
}

impl fmt::Debug for RawDevice {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RawDevice")
            .field("id", &self.id)
            .field("rule", &"<redacted>")
            .field("metadata", &self.metadata)
            .finish()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct RawRule {
    pub id: RuleId,
    pub text: String,
}

impl fmt::Debug for RawRule {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RawRule")
            .field("id", &self.id)
            .field("text", &"<redacted>")
            .finish()
    }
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
    ServiceOwnerChanged {
        has_owner: bool,
        owner: Option<String>,
    },
    SignalGap {
        dropped: u64,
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
            Self::ServiceOwnerChanged { .. } => "ServiceOwnerChanged",
            Self::SignalGap { .. } => "SignalGap",
        };
        write!(formatter, "BackendEvent::{variant}")
    }
}

pub type BackendEventStream = Pin<Box<dyn Stream<Item = BackendEvent> + Send + 'static>>;

/// Result of one backend mutation call.
///
/// `Accepted` means only that the daemon returned a success reply. It never
/// claims persistence or that a later snapshot will show the requested state.
/// `OutcomeUnknown` means the call may have reached the daemon and must never
/// be retried automatically. The Increment 3 engine maps this result into its
/// reconciliation and mutation-hold flow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MutationCallResult {
    Accepted,
    ConfirmedFailure(MutationFailure),
    OutcomeUnknown(MutationUncertainty),
}

impl MutationCallResult {
    /// Map the backend result to the operation-level outcome vocabulary.
    pub const fn operation_outcome(&self) -> MutationOutcome {
        match self {
            Self::Accepted => MutationOutcome::Accepted,
            Self::ConfirmedFailure(_) => MutationOutcome::NotApplied,
            Self::OutcomeUnknown(_) => MutationOutcome::OutcomeUnknown,
        }
    }
}

/// A definite failure where the mutation was not applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MutationFailure {
    /// Explicit Polkit or D-Bus authorization denial.
    PermissionDenied(String),
    /// Explicit bus or daemon rejection before applying the request.
    Rejected(String),
    /// The mutation was not dispatched, including pre-dispatch timeout or
    /// refusal of an invalid or unsupported target.
    NotSent(String),
}

/// Why a dispatched mutation has an ambiguous outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MutationUncertainty {
    /// The mutation call reached the dispatch step but timed out before a reply.
    TimeoutAfterDispatch(String),
    /// The connection carrying the mutation was lost after dispatch.
    ConnectionLostAfterDispatch(String),
    /// A reply arrived but was malformed or did not match the expected signature.
    AmbiguousReply(String),
    /// Another transport failure occurred after dispatch.
    TransportAfterDispatch(String),
}

/// Mutation-only backend port.
///
/// Each method consumes a private, single-use domain target by value. There is
/// no raw-ID, fingerprint, rule-text or caller-supplied persistence method.
/// The adapter dispatches at most once per call and never retries.
///
/// Raw identifiers cannot be passed:
/// ```compile_fail
/// use rusbguard_tui::backend::DbusBackend;
/// use rusbguard_tui::domain::backend::UsbGuardMutationBackend;
/// async fn raw_calls(backend: &DbusBackend) {
///     let _ = backend.apply_temporary_device_policy(1, 0, false).await;
///     let _ = backend.remove_rule(7).await;
/// }
/// ```
pub trait UsbGuardMutationBackend: Send + Sync {
    /// Apply a temporary allow or block to the device bound by the target.
    ///
    /// The adapter must use `applyDevicePolicy(id, target, permanent=false)`
    /// and must not implement permanent device actions.
    fn apply_temporary_device_policy(
        &self,
        target: VerifiedDeviceTarget<'_>,
    ) -> impl Future<Output = MutationCallResult> + Send;

    /// Remove exactly the rule bound by the target.
    ///
    /// The target is minted by the guard only for a session-provenance rule
    /// with exact identity. Existing rules with unknown provenance cannot
    /// produce this target. A success reply never proves persistence.
    fn remove_rule(
        &self,
        target: VerifiedRuleTarget<'_>,
    ) -> impl Future<Output = MutationCallResult> + Send;
}

/// The read-only backend contract. Mutation operations live in the separate
/// [`UsbGuardMutationBackend`] port and consume verified targets.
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

    /// Return and reset the count of signals dropped by a bounded queue.
    fn take_dropped_signal_count(&self) -> u64 {
        0
    }
}
