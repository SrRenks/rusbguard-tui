use std::fmt;
use std::time::Instant;

use crate::domain::identity::{ConnectionGeneration, RuleId, SnapshotRevision};
use crate::domain::reject::RejectAnalysis;
use crate::domain::rule::RuleProvenance;
use crate::domain::state::ReadOnlyState;

use super::guard::ActionGuard;
use super::offer::{GuardError, OfferId};

/// A non-authoritative handle to a rule in one engine snapshot.
///
/// The raw rule text can contain serials or hashes, so it is kept private and
/// redacted from `Debug`. It is not a mutation token.
#[derive(Clone, PartialEq, Eq)]
pub struct RuleHandle {
    connection_generation: ConnectionGeneration,
    snapshot_revision: SnapshotRevision,
    rule_id: RuleId,
    raw_text: String,
    position: usize,
    provenance: RuleProvenance,
}

impl RuleHandle {
    pub fn from_state(state: &ReadOnlyState, position: usize) -> Option<Self> {
        let rule = state.rules().get(position)?;
        Some(Self {
            connection_generation: state.generation(),
            snapshot_revision: state.snapshot_revision(),
            rule_id: rule.id,
            raw_text: rule.raw_text.clone(),
            position,
            provenance: rule.provenance(),
        })
    }

    pub const fn rule_id(&self) -> RuleId {
        self.rule_id
    }

    pub const fn position(&self) -> usize {
        self.position
    }

    pub const fn connection_generation(&self) -> ConnectionGeneration {
        self.connection_generation
    }

    pub const fn snapshot_revision(&self) -> SnapshotRevision {
        self.snapshot_revision
    }

    pub const fn provenance(&self) -> RuleProvenance {
        self.provenance
    }

    pub(super) fn raw_text(&self) -> &str {
        &self.raw_text
    }
}

impl fmt::Debug for RuleHandle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RuleHandle")
            .field("connection_generation", &self.connection_generation)
            .field("snapshot_revision", &self.snapshot_revision)
            .field("rule_id", &self.rule_id)
            .field("position", &self.position)
            .field("provenance", &self.provenance)
            .field("raw_text", &"<redacted>")
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleRemovalBasis {
    pub(super) handle: RuleHandle,
    pub(super) reject_analysis: RejectAnalysis,
}

impl RuleRemovalBasis {
    pub(super) fn new(handle: RuleHandle, reject_analysis: RejectAnalysis) -> Self {
        Self {
            handle,
            reject_analysis,
        }
    }

    pub fn rule_id(&self) -> RuleId {
        self.handle.rule_id
    }

    pub fn connection_generation(&self) -> ConnectionGeneration {
        self.handle.connection_generation
    }

    pub fn snapshot_revision(&self) -> SnapshotRevision {
        self.handle.snapshot_revision
    }

    pub const fn provenance(&self) -> RuleProvenance {
        self.handle.provenance
    }

    pub(super) fn handle(&self) -> &RuleHandle {
        &self.handle
    }
}

/// A confirmed rule removal that still requires immediate verification.
///
/// Like [`ConfirmedIntent`](super::ConfirmedIntent), it borrows the guard and
/// is consumed by verification.
///
/// It is not `Clone`:
/// ```compile_fail
/// use usbguard_tui_rs::domain::action_guard::ConfirmedRuleRemoval;
/// fn require_clone<T: Clone>() {}
/// require_clone::<ConfirmedRuleRemoval<'static>>();
/// ```
///
/// Its constructor is not public:
/// ```compile_fail
/// use usbguard_tui_rs::domain::action_guard::ConfirmedRuleRemoval;
/// let _ = ConfirmedRuleRemoval::new(unreachable!(), unreachable!(), unreachable!(), unreachable!());
/// ```
pub struct ConfirmedRuleRemoval<'guard> {
    guard: &'guard mut ActionGuard,
    operation_id: OfferId,
    basis: RuleRemovalBasis,
    expires_at: Instant,
}

impl<'guard> ConfirmedRuleRemoval<'guard> {
    pub(super) fn new(
        guard: &'guard mut ActionGuard,
        operation_id: OfferId,
        basis: RuleRemovalBasis,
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

    pub fn rule_id(&self) -> RuleId {
        self.basis.rule_id()
    }

    pub fn connection_generation(&self) -> ConnectionGeneration {
        self.basis.connection_generation()
    }

    pub fn snapshot_revision(&self) -> SnapshotRevision {
        self.basis.snapshot_revision()
    }

    pub const fn expires_at(&self) -> Instant {
        self.expires_at
    }

    /// Immediately revalidate and mint the single-use rule target.
    pub fn verify(
        self,
        state: &ReadOnlyState,
        now: Instant,
    ) -> Result<VerifiedRuleTarget<'guard>, GuardError> {
        if now >= self.expires_at {
            return Err(GuardError::OfferExpired);
        }
        let Self {
            guard,
            operation_id,
            basis,
            expires_at: _,
        } = self;
        let current = guard.validate_rule_removal_action(state, basis.handle())?;
        if current != basis {
            return Err(GuardError::OfferInvalidated);
        }
        guard.record_operation(
            operation_id,
            basis.connection_generation(),
            basis.snapshot_revision(),
        );
        Ok(VerifiedRuleTarget::new(guard, operation_id, &basis))
    }
}

impl fmt::Debug for ConfirmedRuleRemoval<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConfirmedRuleRemoval")
            .field("operation_id", &self.operation_id)
            .field("rule_id", &self.basis.rule_id())
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// A single-use authorization to attempt one exact rule removal.
///
/// It is not `Clone`:
/// ```compile_fail
/// use usbguard_tui_rs::domain::action_guard::VerifiedRuleTarget;
/// fn require_clone<T: Clone>() {}
/// require_clone::<VerifiedRuleTarget<'static>>();
/// ```
///
/// Its constructor is not public:
/// ```compile_fail
/// use usbguard_tui_rs::domain::action_guard::VerifiedRuleTarget;
/// let _ = VerifiedRuleTarget::new(unreachable!(), unreachable!(), unreachable!());
/// ```
pub struct VerifiedRuleTarget<'guard> {
    _guard: &'guard mut ActionGuard,
    operation_id: OfferId,
    rule_id: RuleId,
    position: usize,
    connection_generation: ConnectionGeneration,
    snapshot_revision: SnapshotRevision,
    raw_text: String,
    provenance: RuleProvenance,
}

impl<'guard> VerifiedRuleTarget<'guard> {
    fn new(
        guard: &'guard mut ActionGuard,
        operation_id: OfferId,
        basis: &RuleRemovalBasis,
    ) -> Self {
        Self {
            _guard: guard,
            operation_id,
            rule_id: basis.handle.rule_id,
            position: basis.handle.position,
            connection_generation: basis.handle.connection_generation,
            snapshot_revision: basis.handle.snapshot_revision,
            raw_text: basis.handle.raw_text.clone(),
            provenance: basis.handle.provenance,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn into_parts(self) -> VerifiedRuleTargetParts {
        VerifiedRuleTargetParts {
            operation_id: self.operation_id,
            rule_id: self.rule_id,
            position: self.position,
            connection_generation: self.connection_generation,
            snapshot_revision: self.snapshot_revision,
            provenance: self.provenance,
        }
    }
}

impl fmt::Debug for VerifiedRuleTarget<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("VerifiedRuleTarget")
            .field("operation_id", &self.operation_id)
            .field("rule_id", &self.rule_id)
            .field("position", &self.position)
            .field("connection_generation", &self.connection_generation)
            .field("snapshot_revision", &self.snapshot_revision)
            .field("provenance", &self.provenance)
            .field("raw_text_present", &!self.raw_text.is_empty())
            .field("raw_text", &"<redacted>")
            .finish()
    }
}

#[derive(Debug)]
#[allow(dead_code)]
pub(crate) struct VerifiedRuleTargetParts {
    pub(crate) operation_id: OfferId,
    pub(crate) rule_id: RuleId,
    pub(crate) position: usize,
    pub(crate) connection_generation: ConnectionGeneration,
    pub(crate) snapshot_revision: SnapshotRevision,
    pub(crate) provenance: RuleProvenance,
}
