use std::time::{Duration, Instant};

use crate::domain::identity::{ConnectionGeneration, SnapshotRevision};
use crate::domain::reject::RejectImpact;
use crate::domain::state::ReadOnlyState;

use super::device::{
    ActionBasis, ConfirmedIntent, DeviceAction, DeviceHandle, Persistence, PersistenceCapability,
};
use super::offer::{ActionOffer, GuardError, MutationHold, OfferId, OfferKind};
use super::rule::{ConfirmedRuleRemoval, RuleHandle, RuleRemovalBasis};

/// Confirmation lifetime from offer creation, in seconds.
pub const CONFIRMATION_TTL: Duration = Duration::from_secs(60);

enum StoredOffer {
    Device {
        id: OfferId,
        expires_at: Instant,
        basis: Box<ActionBasis>,
    },
    RuleRemoval {
        id: OfferId,
        expires_at: Instant,
        basis: Box<RuleRemovalBasis>,
    },
}

impl StoredOffer {
    fn id(&self) -> OfferId {
        match self {
            Self::Device { id, .. } | Self::RuleRemoval { id, .. } => *id,
        }
    }

    fn expires_at(&self) -> Instant {
        match self {
            Self::Device { expires_at, .. } | Self::RuleRemoval { expires_at, .. } => *expires_at,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct VerifiedOperation {
    id: OfferId,
    generation: ConnectionGeneration,
    revision: SnapshotRevision,
}

/// Owns the single active offer, mutation serialization and unknown-outcome
/// hold for guarded operations.
///
/// The guard does not own backend handles and cannot call D-Bus. Verified
/// targets borrow this value, so only one mutation token can be outstanding
/// for a guard at a time. A confirmed intent also borrows it until verified
/// or dropped.
///
/// While a verified target is alive, borrowing the guard again fails to
/// compile:
/// ```compile_fail
/// use std::time::Instant;
/// use rusbguard_tui::domain::action_guard::{
///     ActionGuard, DeviceAction, DeviceHandle, Persistence,
/// };
/// use rusbguard_tui::domain::{ConnectionGeneration, DeviceId, ReadOnlyState};
/// use rusbguard_tui::domain::backend::RawDevice;
///
/// let mut state = ReadOnlyState::new(ConnectionGeneration::new(1));
/// state.set_connected(ConnectionGeneration::new(1));
/// state.replace_devices(vec![RawDevice {
///     id: DeviceId::new(1),
///     rule: "block id 1:2 name \"Keyboard\"".to_owned(),
///     metadata: None,
/// }]);
/// state.replace_rules(Vec::new());
/// state.set_implicit_policy_target("block");
/// state.set_reject_analysis(Default::default());
/// let handle = DeviceHandle::from_state(&state, DeviceId::new(1)).unwrap();
/// let mut guard = ActionGuard::new();
/// let offer = guard
///     .request_device_offer(&state, &handle, DeviceAction::Block, Persistence::Temporary, Instant::now())
///     .unwrap();
/// let intent = guard.confirm_device_offer(&state, offer.id(), Instant::now()).unwrap();
/// let _target = intent.verify(&state, Instant::now()).unwrap();
/// let _second = guard.request_device_offer(
///     &state,
///     &handle,
///     DeviceAction::Block,
///     Persistence::Temporary,
///     Instant::now(),
/// );
/// drop(_target);
/// ```
pub struct ActionGuard {
    next_offer_id: u64,
    active_offer: Option<StoredOffer>,
    hold: Option<MutationHold>,
    last_operation: Option<VerifiedOperation>,
}

impl Default for ActionGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl ActionGuard {
    pub const fn new() -> Self {
        Self {
            next_offer_id: 1,
            active_offer: None,
            hold: None,
            last_operation: None,
        }
    }

    pub fn hold(&self) -> Option<&MutationHold> {
        self.hold.as_ref()
    }

    pub fn request_device_offer(
        &mut self,
        state: &ReadOnlyState,
        handle: &DeviceHandle,
        action: DeviceAction,
        persistence: Persistence,
        now: Instant,
    ) -> Result<ActionOffer, GuardError> {
        if self.hold.is_some() {
            return Err(GuardError::MutationHoldActive);
        }
        let basis = self.validate_device_action(state, handle, action, persistence)?;
        let id = self.take_next_offer_id();
        let expires_at = now + CONFIRMATION_TTL;
        self.active_offer = Some(StoredOffer::Device {
            id,
            expires_at,
            basis: Box::new(basis),
        });
        Ok(ActionOffer::new(
            id,
            OfferKind::Device {
                action,
                persistence,
            },
            expires_at,
        ))
    }

    pub fn request_rule_removal_offer(
        &mut self,
        state: &ReadOnlyState,
        handle: &RuleHandle,
        now: Instant,
    ) -> Result<ActionOffer, GuardError> {
        if self.hold.is_some() {
            return Err(GuardError::MutationHoldActive);
        }
        let basis = self.validate_rule_removal_action(state, handle)?;
        let id = self.take_next_offer_id();
        let expires_at = now + CONFIRMATION_TTL;
        self.active_offer = Some(StoredOffer::RuleRemoval {
            id,
            expires_at,
            basis: Box::new(basis),
        });
        Ok(ActionOffer::new(id, OfferKind::RuleRemoval, expires_at))
    }

    pub fn confirm_device_offer<'guard>(
        &'guard mut self,
        state: &ReadOnlyState,
        offer_id: OfferId,
        now: Instant,
    ) -> Result<ConfirmedIntent<'guard>, GuardError> {
        if self.hold.is_some() {
            return Err(GuardError::MutationHoldActive);
        }
        let Some(stored) = self.active_offer.as_ref() else {
            return Err(GuardError::OfferNotFound);
        };
        let stored_id = stored.id();
        let expires_at = stored.expires_at();
        let is_device = matches!(stored, StoredOffer::Device { .. });
        if stored_id != offer_id {
            return Err(GuardError::OfferNotFound);
        }
        if now >= expires_at {
            self.active_offer = None;
            return Err(GuardError::OfferExpired);
        }
        if !is_device {
            return Err(GuardError::OfferKindMismatch);
        }
        let Some(StoredOffer::Device {
            id,
            expires_at,
            basis,
        }) = self.active_offer.take()
        else {
            return Err(GuardError::OfferNotFound);
        };
        let handle = basis.handle();
        if state.generation() != handle.connection_generation()
            || state.snapshot_revision() != handle.snapshot_revision()
        {
            return Err(GuardError::OfferInvalidated);
        }
        let current =
            self.validate_device_action(state, handle, basis.action(), basis.persistence())?;
        if current != *basis {
            return Err(GuardError::OfferInvalidated);
        }
        Ok(ConfirmedIntent::new(self, id, *basis, expires_at))
    }

    pub fn confirm_rule_removal_offer<'guard>(
        &'guard mut self,
        state: &ReadOnlyState,
        offer_id: OfferId,
        now: Instant,
    ) -> Result<ConfirmedRuleRemoval<'guard>, GuardError> {
        if self.hold.is_some() {
            return Err(GuardError::MutationHoldActive);
        }
        let Some(stored) = self.active_offer.as_ref() else {
            return Err(GuardError::OfferNotFound);
        };
        let stored_id = stored.id();
        let expires_at = stored.expires_at();
        let is_rule = matches!(stored, StoredOffer::RuleRemoval { .. });
        if stored_id != offer_id {
            return Err(GuardError::OfferNotFound);
        }
        if now >= expires_at {
            self.active_offer = None;
            return Err(GuardError::OfferExpired);
        }
        if !is_rule {
            return Err(GuardError::OfferKindMismatch);
        }
        let Some(StoredOffer::RuleRemoval {
            id,
            expires_at,
            basis,
        }) = self.active_offer.take()
        else {
            return Err(GuardError::OfferNotFound);
        };
        let handle = basis.handle();
        if state.generation() != handle.connection_generation()
            || state.snapshot_revision() != handle.snapshot_revision()
        {
            return Err(GuardError::OfferInvalidated);
        }
        let current = self.validate_rule_removal_action(state, handle)?;
        if current != *basis {
            return Err(GuardError::OfferInvalidated);
        }
        Ok(ConfirmedRuleRemoval::new(self, id, *basis, expires_at))
    }

    pub(super) fn validate_device_action(
        &self,
        state: &ReadOnlyState,
        handle: &DeviceHandle,
        action: DeviceAction,
        persistence: Persistence,
    ) -> Result<ActionBasis, GuardError> {
        if !state.is_mutation_ready() {
            return Err(GuardError::StateNotReady);
        }
        if handle.connection_generation() != state.generation()
            || handle.snapshot_revision() != state.snapshot_revision()
        {
            return Err(GuardError::DeviceChanged);
        }
        let device = state
            .device(handle.device_id())
            .ok_or(GuardError::DeviceChanged)?;
        if device.fingerprint != *handle.fingerprint() || device.target != Some(handle.target()) {
            return Err(GuardError::DeviceChanged);
        }
        if action == DeviceAction::Reject {
            return Err(GuardError::UnsupportedAction);
        }
        if !PersistenceCapability::current().allows(persistence) {
            return Err(GuardError::PermanentActionsUnavailable);
        }
        let reject_analysis = state
            .reject_analysis()
            .ok_or(GuardError::StateNotReady)?
            .clone();
        let reject_impact = reject_analysis
            .impact_for(handle.device_id())
            .cloned()
            .ok_or(GuardError::StateNotReady)?;
        if action == DeviceAction::Allow
            && (!reject_analysis.all_probes_succeeded()
                || !matches!(reject_impact, RejectImpact::Clear { .. }))
        {
            return Err(GuardError::AllowNotPermitted);
        }
        let implicit_policy_target = state
            .implicit_policy_target()
            .ok_or(GuardError::StateNotReady)?
            .to_owned();
        Ok(ActionBasis::new(
            handle.clone(),
            action,
            persistence,
            implicit_policy_target,
            reject_analysis,
            reject_impact,
        ))
    }

    pub(super) fn validate_rule_removal_action(
        &self,
        state: &ReadOnlyState,
        handle: &RuleHandle,
    ) -> Result<RuleRemovalBasis, GuardError> {
        if !state.is_mutation_ready() {
            return Err(GuardError::StateNotReady);
        }
        let reject_analysis = state
            .reject_analysis()
            .ok_or(GuardError::StateNotReady)?
            .clone();
        if !reject_analysis.all_probes_succeeded() {
            return Err(GuardError::RuleAnalysisUnavailable);
        }
        if handle.connection_generation() != state.generation()
            || handle.snapshot_revision() != state.snapshot_revision()
        {
            return Err(GuardError::RuleChanged);
        }
        let rule = state
            .rules()
            .get(handle.position())
            .ok_or(GuardError::RuleChanged)?;
        if rule.id != handle.rule_id()
            || rule.raw_text != handle.raw_text()
            || rule.provenance() != handle.provenance()
        {
            return Err(GuardError::RuleChanged);
        }
        if !handle.provenance().is_session_added() {
            return Err(GuardError::RuleProvenanceUnknown);
        }
        if rule.parse_error.is_some() || rule.selector.is_none() || rule.target.is_none() {
            return Err(GuardError::RuleNotEligible);
        }
        Ok(RuleRemovalBasis::new(handle.clone(), reject_analysis))
    }

    pub(super) fn record_operation(
        &mut self,
        operation_id: OfferId,
        generation: ConnectionGeneration,
        revision: SnapshotRevision,
    ) {
        self.last_operation = Some(VerifiedOperation {
            id: operation_id,
            generation,
            revision,
        });
    }

    /// Enter the unknown-outcome hold for the most recently verified
    /// operation. The hold remains until a fresh state and explicit
    /// acknowledgement clear it.
    pub fn enter_mutation_hold(
        &mut self,
        operation_id: OfferId,
        now: Instant,
    ) -> Result<(), GuardError> {
        if self.hold.is_some() {
            return Err(GuardError::HoldAlreadyActive);
        }
        let Some(operation) = self.last_operation.take() else {
            return Err(GuardError::NoVerifiedOperation);
        };
        if operation.id != operation_id {
            self.last_operation = Some(operation);
            return Err(GuardError::NoVerifiedOperation);
        }
        self.active_offer = None;
        self.hold = Some(MutationHold::new(
            operation.id,
            operation.generation,
            operation.revision,
            now,
        ));
        Ok(())
    }

    /// Mark the hold reconciled once a complete fresh read has advanced past
    /// the operation's snapshot revision.
    pub fn mark_hold_reconciled(&mut self, state: &ReadOnlyState) -> Result<(), GuardError> {
        let Some(hold) = self.hold.as_mut() else {
            return Err(GuardError::NoMutationHold);
        };
        if hold.is_reconciled() {
            return Ok(());
        }
        if !state.is_mutation_ready() {
            return Err(GuardError::StateNotReady);
        }
        if state.snapshot_revision() <= hold.snapshot_revision() {
            return Err(GuardError::ReconciliationRequired);
        }
        hold.set_reconciled_revision(state.snapshot_revision());
        Ok(())
    }

    /// Clear the hold only after reconciliation and explicit operator
    /// acknowledgement. A reconciled hold never clears automatically.
    pub fn acknowledge_hold(&mut self) -> Result<(), GuardError> {
        let Some(hold) = self.hold.as_ref() else {
            return Err(GuardError::NoMutationHold);
        };
        if !hold.is_reconciled() {
            return Err(GuardError::HoldNotReconciled);
        }
        self.hold = None;
        Ok(())
    }

    fn take_next_offer_id(&mut self) -> OfferId {
        let id = OfferId::new(self.next_offer_id);
        self.next_offer_id = self.next_offer_id.wrapping_add(1);
        id
    }
}
