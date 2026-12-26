use std::time::Instant;

use thiserror::Error;

use crate::domain::identity::{ConnectionGeneration, SnapshotRevision};

use super::device::{DeviceAction, Persistence};

/// Opaque identifier for a confirmation offer and its operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OfferId(u64);

impl OfferId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// The operator-visible operation represented by an offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferKind {
    Device {
        action: DeviceAction,
        persistence: Persistence,
    },
    RuleRemoval,
}

/// A fresh, expiring offer returned to the engine and UI.
///
/// The display view belongs to the engine's snapshot; this type carries only
/// the opaque identity, operation kind and deadline needed to confirm it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionOffer {
    id: OfferId,
    kind: OfferKind,
    expires_at: Instant,
}

impl ActionOffer {
    pub(super) const fn new(id: OfferId, kind: OfferKind, expires_at: Instant) -> Self {
        Self {
            id,
            kind,
            expires_at,
        }
    }

    pub const fn id(&self) -> OfferId {
        self.id
    }

    pub const fn kind(&self) -> OfferKind {
        self.kind
    }

    pub const fn expires_at(&self) -> Instant {
        self.expires_at
    }

    #[cfg(test)]
    pub(crate) fn for_test(id: u64, kind: OfferKind, expires_at: Instant) -> Self {
        Self {
            id: OfferId::new(id),
            kind,
            expires_at,
        }
    }
}

/// Domain-level outcome vocabulary for Phase 2 operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutationOutcome {
    NotApplied,
    Accepted,
    ObservedApplied,
    RemovedObserved,
    Conflict,
    OutcomeUnknown,
}

/// State that blocks new mutations after an outcome becomes unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutationHold {
    operation_id: OfferId,
    generation: ConnectionGeneration,
    snapshot_revision: SnapshotRevision,
    since: Instant,
    reconciled_revision: Option<SnapshotRevision>,
}

impl MutationHold {
    pub(super) const fn new(
        operation_id: OfferId,
        generation: ConnectionGeneration,
        snapshot_revision: SnapshotRevision,
        since: Instant,
    ) -> Self {
        Self {
            operation_id,
            generation,
            snapshot_revision,
            since,
            reconciled_revision: None,
        }
    }

    pub const fn operation_id(&self) -> OfferId {
        self.operation_id
    }

    pub const fn generation(&self) -> ConnectionGeneration {
        self.generation
    }

    pub const fn snapshot_revision(&self) -> SnapshotRevision {
        self.snapshot_revision
    }

    pub const fn since(&self) -> Instant {
        self.since
    }

    pub const fn reconciled_revision(&self) -> Option<SnapshotRevision> {
        self.reconciled_revision
    }

    pub const fn is_reconciled(&self) -> bool {
        self.reconciled_revision.is_some()
    }

    pub(super) fn set_reconciled_revision(&mut self, revision: SnapshotRevision) {
        self.reconciled_revision = Some(revision);
    }

    #[cfg(test)]
    pub(crate) fn for_test(
        operation_id: OfferId,
        snapshot_revision: SnapshotRevision,
        reconciled: bool,
    ) -> Self {
        Self {
            operation_id,
            generation: ConnectionGeneration::new(1),
            snapshot_revision,
            since: Instant::now(),
            reconciled_revision: reconciled
                .then_some(SnapshotRevision::new(snapshot_revision.get() + 1)),
        }
    }
}

/// Typed reasons an offer or confirmation cannot proceed.
///
/// Messages stay generic so they can be displayed or logged without exposing
/// device serials, hashes or raw rule text.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GuardError {
    #[error("no confirmation offer is active")]
    OfferNotFound,
    #[error("the confirmation offer has expired")]
    OfferExpired,
    #[error("the connection or snapshot changed and invalidated the offer")]
    OfferInvalidated,
    #[error("the active offer is for a different operation")]
    OfferKindMismatch,
    #[error("the connection is not ready or the read state is incomplete")]
    StateNotReady,
    #[error("the selected device no longer matches the offered identity")]
    DeviceChanged,
    #[error("allow is disabled by current reject-rule analysis")]
    AllowNotPermitted,
    #[error(
        "permanent device actions are disabled because persistence cannot be verified through the USBGuard D-Bus API"
    )]
    PermanentActionsUnavailable,
    #[error("this device action is not supported in this phase")]
    UnsupportedAction,
    #[error("rule removal requires provenance established when this process added the rule")]
    RuleProvenanceUnknown,
    #[error("the selected rule no longer matches the offered identity")]
    RuleChanged,
    #[error("the selected rule cannot be removed because its selector is unsupported")]
    RuleNotEligible,
    #[error("rule removal requires a complete reject analysis")]
    RuleAnalysisUnavailable,
    #[error("a mutation outcome is unknown; reconciliation and acknowledgement are required first")]
    MutationHoldActive,
    #[error("a mutation hold is already active")]
    HoldAlreadyActive,
    #[error("no mutation hold is active")]
    NoMutationHold,
    #[error("the mutation hold has not been reconciled")]
    HoldNotReconciled,
    #[error("a fresh read after the unknown outcome is required")]
    ReconciliationRequired,
    #[error("no verified operation matches the requested hold")]
    NoVerifiedOperation,
}
