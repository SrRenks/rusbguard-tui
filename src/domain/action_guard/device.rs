use std::fmt;
use std::time::Instant;

use crate::domain::device::AuthorizationTarget;
use crate::domain::identity::{
    ConnectionGeneration, DeviceFingerprint, DeviceId, SnapshotRevision,
};
use crate::domain::reject::{RejectAnalysis, RejectImpact};
use crate::domain::state::ReadOnlyState;

use super::guard::ActionGuard;
use super::offer::{GuardError, OfferId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceAction {
    Allow,
    Block,
    Reject,
}

impl DeviceAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Block => "block",
            Self::Reject => "reject",
        }
    }

    pub const fn authorization_target(self) -> AuthorizationTarget {
        match self {
            Self::Allow => AuthorizationTarget::Allow,
            Self::Block => AuthorizationTarget::Block,
            Self::Reject => AuthorizationTarget::Reject,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Persistence {
    Temporary,
    Permanent,
}

impl Persistence {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Temporary => "temporary",
            Self::Permanent => "permanent",
        }
    }
}

/// Which persistence scope the current backend capability can prove.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersistenceCapability {
    TemporaryOnly,
}

impl PersistenceCapability {
    pub const fn current() -> Self {
        Self::TemporaryOnly
    }

    pub const fn allows(self, persistence: Persistence) -> bool {
        matches!(
            (self, persistence),
            (Self::TemporaryOnly, Persistence::Temporary)
        )
    }
}

/// A non-authoritative handle to a device observed in one engine snapshot.
///
/// The handle carries enough detail for the guard to reject stale or
/// mismatched selections. It cannot mint a confirmation or target token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceHandle {
    connection_generation: ConnectionGeneration,
    snapshot_revision: SnapshotRevision,
    device_id: DeviceId,
    fingerprint: DeviceFingerprint,
    target: AuthorizationTarget,
}

impl DeviceHandle {
    pub fn from_state(state: &ReadOnlyState, device_id: DeviceId) -> Option<Self> {
        let device = state.device(device_id)?;
        let target = device.target?;
        Some(Self {
            connection_generation: state.generation(),
            snapshot_revision: state.snapshot_revision(),
            device_id,
            fingerprint: device.fingerprint.clone(),
            target,
        })
    }

    pub const fn device_id(&self) -> DeviceId {
        self.device_id
    }

    pub const fn connection_generation(&self) -> ConnectionGeneration {
        self.connection_generation
    }

    pub const fn snapshot_revision(&self) -> SnapshotRevision {
        self.snapshot_revision
    }

    pub const fn target(&self) -> AuthorizationTarget {
        self.target
    }

    pub(super) fn fingerprint(&self) -> &DeviceFingerprint {
        &self.fingerprint
    }
}

/// All facts bound by a device action confirmation.
///
/// This type is built only by the guard from current state. It is not a
/// backend token; [`VerifiedDeviceTarget`] is the single-use token.
///
/// The constructor and fields are private to the guard module:
/// ```compile_fail
/// use usbguard_tui_rs::domain::action_guard::ActionBasis;
/// let _ = ActionBasis::new(unreachable!(), unreachable!(), unreachable!(), unreachable!(), unreachable!(), unreachable!());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionBasis {
    pub(super) handle: DeviceHandle,
    pub(super) action: DeviceAction,
    pub(super) persistence: Persistence,
    pub(super) implicit_policy_target: String,
    pub(super) reject_analysis: RejectAnalysis,
    pub(super) reject_impact: RejectImpact,
}

impl ActionBasis {
    pub(super) fn new(
        handle: DeviceHandle,
        action: DeviceAction,
        persistence: Persistence,
        implicit_policy_target: String,
        reject_analysis: RejectAnalysis,
        reject_impact: RejectImpact,
    ) -> Self {
        Self {
            handle,
            action,
            persistence,
            implicit_policy_target,
            reject_analysis,
            reject_impact,
        }
    }

    pub fn device_id(&self) -> DeviceId {
        self.handle.device_id
    }

    pub fn connection_generation(&self) -> ConnectionGeneration {
        self.handle.connection_generation
    }

    pub fn snapshot_revision(&self) -> SnapshotRevision {
        self.handle.snapshot_revision
    }

    pub const fn action(&self) -> DeviceAction {
        self.action
    }

    pub const fn persistence(&self) -> Persistence {
        self.persistence
    }

    pub fn implicit_policy_target(&self) -> &str {
        &self.implicit_policy_target
    }

    pub fn reject_impact(&self) -> &RejectImpact {
        &self.reject_impact
    }

    pub(super) fn handle(&self) -> &DeviceHandle {
        &self.handle
    }
}

/// A confirmed device action that still requires immediate verification.
///
/// The value borrows the guard, so no new offer or mutation can start before
/// it is verified or dropped. Verification consumes it.
///
/// It is not `Clone`:
/// ```compile_fail
/// use usbguard_tui_rs::domain::action_guard::ConfirmedIntent;
/// fn require_clone<T: Clone>() {}
/// require_clone::<ConfirmedIntent<'static>>();
/// ```
///
/// Its constructor is not public:
/// ```compile_fail
/// use usbguard_tui_rs::domain::action_guard::ConfirmedIntent;
/// let _ = ConfirmedIntent::new(unreachable!(), unreachable!(), unreachable!(), unreachable!());
/// ```
pub struct ConfirmedIntent<'guard> {
    guard: &'guard mut ActionGuard,
    operation_id: OfferId,
    basis: ActionBasis,
    expires_at: Instant,
}

impl<'guard> ConfirmedIntent<'guard> {
    pub(super) fn new(
        guard: &'guard mut ActionGuard,
        operation_id: OfferId,
        basis: ActionBasis,
        expires_at: Instant,
    ) -> Self {
        Self {
            guard,
            operation_id,
            basis,
            expires_at,
        }
    }

    pub const fn operation_id(&self) -> OfferId {
        self.operation_id
    }

    pub fn device_id(&self) -> DeviceId {
        self.basis.device_id()
    }

    pub fn connection_generation(&self) -> ConnectionGeneration {
        self.basis.connection_generation()
    }

    pub fn snapshot_revision(&self) -> SnapshotRevision {
        self.basis.snapshot_revision()
    }

    pub const fn action(&self) -> DeviceAction {
        self.basis.action()
    }

    pub const fn persistence(&self) -> Persistence {
        self.basis.persistence()
    }

    pub const fn expires_at(&self) -> Instant {
        self.expires_at
    }

    /// Immediately revalidate the bound state and mint the single-use target.
    ///
    /// The token borrows the same guard for its lifetime. Any revision,
    /// generation, identity, reject-analysis or parameter change invalidates
    /// this intent and produces no token.
    pub fn verify(
        self,
        state: &ReadOnlyState,
        now: Instant,
    ) -> Result<VerifiedDeviceTarget<'guard>, GuardError> {
        if now >= self.expires_at {
            return Err(GuardError::OfferExpired);
        }
        let Self {
            guard,
            operation_id,
            basis,
            expires_at: _,
        } = self;
        let current = guard.validate_device_action(
            state,
            basis.handle(),
            basis.action(),
            basis.persistence(),
        )?;
        if current != basis {
            return Err(GuardError::OfferInvalidated);
        }
        guard.record_operation(
            operation_id,
            basis.connection_generation(),
            basis.snapshot_revision(),
        );
        Ok(VerifiedDeviceTarget::new(guard, operation_id, &basis))
    }
}

impl fmt::Debug for ConfirmedIntent<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConfirmedIntent")
            .field("operation_id", &self.operation_id)
            .field("device_id", &self.basis.device_id())
            .field("action", &self.basis.action())
            .field("persistence", &self.basis.persistence())
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// A single-use, guard-owned authorization to attempt one device mutation.
///
/// It is not `Clone`:
/// ```compile_fail
/// use usbguard_tui_rs::domain::action_guard::VerifiedDeviceTarget;
/// fn require_clone<T: Clone>() {}
/// require_clone::<VerifiedDeviceTarget<'static>>();
/// ```
///
/// Its constructor is not public:
/// ```compile_fail
/// use usbguard_tui_rs::domain::action_guard::VerifiedDeviceTarget;
/// let _ = VerifiedDeviceTarget::new(unreachable!(), unreachable!(), unreachable!());
/// ```
pub struct VerifiedDeviceTarget<'guard> {
    _guard: &'guard mut ActionGuard,
    operation_id: OfferId,
    device_id: DeviceId,
    connection_generation: ConnectionGeneration,
    snapshot_revision: SnapshotRevision,
    fingerprint: DeviceFingerprint,
    action: DeviceAction,
    persistence: Persistence,
}

impl<'guard> VerifiedDeviceTarget<'guard> {
    fn new(guard: &'guard mut ActionGuard, operation_id: OfferId, basis: &ActionBasis) -> Self {
        Self {
            _guard: guard,
            operation_id,
            device_id: basis.device_id(),
            connection_generation: basis.connection_generation(),
            snapshot_revision: basis.snapshot_revision(),
            fingerprint: basis.handle.fingerprint().clone(),
            action: basis.action(),
            persistence: basis.persistence(),
        }
    }

    /// Consume the token and return the fields a future guarded backend
    /// adapter needs. The backend operation must accept the token by value.
    #[allow(dead_code)]
    pub(crate) fn into_parts(self) -> VerifiedDeviceTargetParts {
        VerifiedDeviceTargetParts {
            operation_id: self.operation_id,
            device_id: self.device_id,
            connection_generation: self.connection_generation,
            snapshot_revision: self.snapshot_revision,
            fingerprint: self.fingerprint,
            action: self.action,
            persistence: self.persistence,
        }
    }
}

impl fmt::Debug for VerifiedDeviceTarget<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("VerifiedDeviceTarget")
            .field("operation_id", &self.operation_id)
            .field("device_id", &self.device_id)
            .field("connection_generation", &self.connection_generation)
            .field("snapshot_revision", &self.snapshot_revision)
            .field("action", &self.action)
            .field("persistence", &self.persistence)
            .field("fingerprint", &self.fingerprint)
            .finish()
    }
}

#[derive(Debug)]
#[allow(dead_code)]
pub(crate) struct VerifiedDeviceTargetParts {
    pub(crate) operation_id: OfferId,
    pub(crate) device_id: DeviceId,
    pub(crate) connection_generation: ConnectionGeneration,
    pub(crate) snapshot_revision: SnapshotRevision,
    pub(crate) fingerprint: DeviceFingerprint,
    pub(crate) action: DeviceAction,
    pub(crate) persistence: Persistence,
}
