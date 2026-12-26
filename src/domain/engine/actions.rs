use std::time::Instant;

use crate::domain::action_guard::{
    DeviceAction, DeviceHandle, GuardError, MutationOutcome, OfferId, Persistence, RuleHandle,
};
use crate::domain::backend::{
    MutationCallResult, MutationFailure, MutationUncertainty, UsbGuardBackend,
    UsbGuardMutationBackend,
};
use crate::domain::device::AuthorizationTarget;
use crate::domain::identity::{DeviceFingerprint, DeviceId, RuleId};
use crate::domain::rule::RuleRecord;

use super::{
    Engine, EngineError, OfferSubject, OfferView, OperationReport, PendingKind, PendingOffer,
    query_rule_candidates, read_fresh,
};

struct DeviceExpectation {
    device_id: DeviceId,
    fingerprint: DeviceFingerprint,
    expected_target: AuthorizationTarget,
}

impl Engine {
    pub async fn request_device_offer<B: UsbGuardBackend + UsbGuardMutationBackend>(
        &self,
        backend: &B,
        device_id: DeviceId,
        action: DeviceAction,
    ) -> Result<OfferView, EngineError> {
        *self.pending_offer.lock().unwrap() = None;
        let _ = self.refresh(backend).await;
        let state = self.state.lock().unwrap().clone();
        let now = Instant::now();
        let handle =
            DeviceHandle::from_state(&state, device_id).ok_or(GuardError::DeviceChanged)?;
        let mut guard = self
            .guard
            .try_lock()
            .map_err(|_| EngineError::MutationInProgress)?;
        let offer =
            guard.request_device_offer(&state, &handle, action, Persistence::Temporary, now)?;
        let device = state.device(device_id).ok_or(GuardError::DeviceChanged)?;
        let current_target = device.target.ok_or(GuardError::DeviceChanged)?;
        let analysis = state.reject_analysis().ok_or(GuardError::StateNotReady)?;
        let reject_impact = analysis
            .impact_for(device_id)
            .cloned()
            .ok_or(GuardError::StateNotReady)?;
        let view = OfferView {
            offer,
            subject: OfferSubject::Device {
                device_id,
                display_label: device.display_label(),
                action,
                persistence: Persistence::Temporary,
                current_target,
                reject_impact,
                reject_candidates: analysis.candidates.clone(),
            },
            connection_generation: state.generation(),
            snapshot_revision: state.snapshot_revision(),
        };
        *self.pending_offer.lock().unwrap() = Some(PendingOffer {
            offer_id: offer.id(),
            kind: PendingKind::Device {
                device_id,
                fingerprint: device.fingerprint.clone(),
                expected_target: action.authorization_target(),
            },
        });
        Ok(view)
    }

    pub async fn request_rule_removal_offer<B: UsbGuardBackend + UsbGuardMutationBackend>(
        &self,
        backend: &B,
        rule_id: RuleId,
    ) -> Result<OfferView, EngineError> {
        *self.pending_offer.lock().unwrap() = None;
        let _ = self.refresh(backend).await;
        let state = self.state.lock().unwrap().clone();
        if !state.is_mutation_ready() {
            return Err(GuardError::StateNotReady.into());
        }
        let positions: Vec<usize> = state
            .rules()
            .iter()
            .enumerate()
            .filter_map(|(position, rule)| (rule.id == rule_id).then_some(position))
            .collect();
        if positions.len() != 1 {
            return Err(GuardError::RuleChanged.into());
        }
        let position = positions[0];
        let rule = &state.rules()[position];
        if !rule.is_session_added() {
            return Err(GuardError::RuleProvenanceUnknown.into());
        }
        if rule.parse_error.is_some() || rule.selector.is_none() || rule.target.is_none() {
            return Err(GuardError::RuleNotEligible.into());
        }
        let analysis = state.reject_analysis().ok_or(GuardError::StateNotReady)?;
        if !analysis.all_probes_succeeded() {
            return Err(GuardError::RuleAnalysisUnavailable.into());
        }
        let selector_body = rule
            .selector
            .as_ref()
            .ok_or(GuardError::RuleNotEligible)?
            .body()
            .to_owned();
        let raw_text = rule.raw_text.clone();
        let candidate_devices = query_rule_candidates(backend, &selector_body)
            .await
            .map_err(|error| EngineError::RulePreviewUnavailable(error.to_string()))?;
        let mut guard = self
            .guard
            .try_lock()
            .map_err(|_| EngineError::MutationInProgress)?;
        let handle = RuleHandle::from_state(&state, position).ok_or(GuardError::RuleChanged)?;
        let now = Instant::now();
        let offer = guard.request_rule_removal_offer(&state, &handle, now)?;
        let view = OfferView {
            offer,
            subject: OfferSubject::RuleRemoval {
                rule_id,
                position,
                candidate_devices: candidate_devices.clone(),
            },
            connection_generation: state.generation(),
            snapshot_revision: state.snapshot_revision(),
        };
        *self.pending_offer.lock().unwrap() = Some(PendingOffer {
            offer_id: offer.id(),
            kind: PendingKind::RuleRemoval {
                rule_id,
                raw_text,
                position,
                candidate_devices,
            },
        });
        Ok(view)
    }

    pub async fn confirm_offer<B: UsbGuardBackend + UsbGuardMutationBackend>(
        &self,
        backend: &B,
        offer_id: OfferId,
    ) -> Result<OperationReport, EngineError> {
        self.confirm_offer_with_now(backend, offer_id, Instant::now())
            .await
    }

    pub(super) async fn confirm_offer_with_now<B: UsbGuardBackend + UsbGuardMutationBackend>(
        &self,
        backend: &B,
        offer_id: OfferId,
        now: Instant,
    ) -> Result<OperationReport, EngineError> {
        let clock_start = Instant::now();
        let pending = {
            let mut slot = self.pending_offer.lock().unwrap();
            let Some(offer) = slot.as_ref() else {
                return Err(EngineError::OfferNotFound);
            };
            if offer.offer_id != offer_id {
                return Err(EngineError::OfferNotFound);
            }
            slot.take().expect("offer checked above")
        };

        if self.guard.try_lock().is_err() {
            return Err(EngineError::MutationInProgress);
        }
        match pending.kind {
            PendingKind::Device {
                device_id,
                fingerprint,
                expected_target,
            } => {
                let expected_revision = self.state.lock().unwrap().snapshot_revision();
                let fresh = read_fresh(backend).await;
                let data = match fresh.preflight_data() {
                    Ok(data) => data,
                    Err(detail) => {
                        self.apply_fresh_read(fresh, expected_revision);
                        return Ok(self.not_applied(
                            offer_id,
                            MutationFailure::NotSent(format!("preflight failed: {detail}")),
                        ));
                    }
                };
                let state = self.state.lock().unwrap().clone();
                let verification = state.build_verification_state(
                    &data.devices,
                    &data.rules,
                    data.parameter,
                    data.analysis,
                );
                let dispatch_now = now + clock_start.elapsed();
                let mut guard = self
                    .guard
                    .try_lock()
                    .map_err(|_| EngineError::MutationInProgress)?;
                let intent = match guard.confirm_device_offer(&state, offer_id, dispatch_now) {
                    Ok(intent) => intent,
                    Err(error) => {
                        drop(guard);
                        self.apply_fresh_read(fresh, expected_revision);
                        return Err(EngineError::Guard(error));
                    }
                };
                let target = match intent.verify(&verification, dispatch_now) {
                    Ok(target) => target,
                    Err(error) => {
                        drop(guard);
                        self.apply_fresh_read(fresh, expected_revision);
                        return Ok(self.not_applied(
                            offer_id,
                            MutationFailure::NotSent(format!("preflight conflict: {error}")),
                        ));
                    }
                };
                let call = backend.apply_temporary_device_policy(target).await;
                drop(guard);
                self.finish_device_operation(
                    backend,
                    offer_id,
                    DeviceExpectation {
                        device_id,
                        fingerprint,
                        expected_target,
                    },
                    call,
                    dispatch_now,
                )
                .await
            }
            PendingKind::RuleRemoval {
                rule_id,
                raw_text,
                position,
                candidate_devices,
            } => {
                let expected_revision = self.state.lock().unwrap().snapshot_revision();
                let fresh = read_fresh(backend).await;
                let data = match fresh.preflight_data() {
                    Ok(data) => data,
                    Err(detail) => {
                        self.apply_fresh_read(fresh, expected_revision);
                        return Ok(self.not_applied(
                            offer_id,
                            MutationFailure::NotSent(format!("preflight failed: {detail}")),
                        ));
                    }
                };
                let current_rule = data.rules.iter().find(|rule| rule.id == rule_id);
                let Some(current_rule) = current_rule else {
                    self.apply_fresh_read(fresh, expected_revision);
                    return Ok(self.not_applied(
                        offer_id,
                        MutationFailure::NotSent("preflight conflict: rule disappeared".to_owned()),
                    ));
                };
                if current_rule.text != raw_text {
                    self.apply_fresh_read(fresh, expected_revision);
                    return Ok(self.not_applied(
                        offer_id,
                        MutationFailure::NotSent(
                            "preflight conflict: rule text changed".to_owned(),
                        ),
                    ));
                }
                let recorded = RuleRecord::parse(rule_id, &current_rule.text);
                let Some(selector) = recorded.selector.as_ref() else {
                    self.apply_fresh_read(fresh, expected_revision);
                    return Ok(self.not_applied(
                        offer_id,
                        MutationFailure::NotSent(
                            "preflight conflict: rule selector unavailable".to_owned(),
                        ),
                    ));
                };
                let fresh_candidates = match query_rule_candidates(backend, selector.body()).await {
                    Ok(candidates) => candidates,
                    Err(error) => {
                        self.apply_fresh_read(fresh, expected_revision);
                        return Ok(self.not_applied(
                            offer_id,
                            MutationFailure::NotSent(format!(
                                "preflight conflict: candidate preview failed: {error}"
                            )),
                        ));
                    }
                };
                if fresh_candidates != candidate_devices {
                    self.apply_fresh_read(fresh, expected_revision);
                    return Ok(self.not_applied(
                        offer_id,
                        MutationFailure::NotSent(
                            "preflight conflict: candidate preview changed".to_owned(),
                        ),
                    ));
                }
                let state = self.state.lock().unwrap().clone();
                let verification = state.build_verification_state(
                    &data.devices,
                    &data.rules,
                    data.parameter,
                    data.analysis,
                );
                let dispatch_now = now + clock_start.elapsed();
                let mut guard = self
                    .guard
                    .try_lock()
                    .map_err(|_| EngineError::MutationInProgress)?;
                let intent = match guard.confirm_rule_removal_offer(&state, offer_id, dispatch_now)
                {
                    Ok(intent) => intent,
                    Err(error) => {
                        drop(guard);
                        self.apply_fresh_read(fresh, expected_revision);
                        return Err(EngineError::Guard(error));
                    }
                };
                let target = match intent.verify(&verification, dispatch_now) {
                    Ok(target) => target,
                    Err(error) => {
                        drop(guard);
                        self.apply_fresh_read(fresh, expected_revision);
                        return Ok(self.not_applied(
                            offer_id,
                            MutationFailure::NotSent(format!("preflight conflict: {error}")),
                        ));
                    }
                };
                let call = backend.remove_rule(target).await;
                drop(guard);
                self.finish_rule_operation(backend, offer_id, rule_id, position, call, dispatch_now)
                    .await
            }
        }
    }

    async fn finish_device_operation<B: UsbGuardBackend + UsbGuardMutationBackend>(
        &self,
        backend: &B,
        offer_id: OfferId,
        expectation: DeviceExpectation,
        call: MutationCallResult,
        now: Instant,
    ) -> Result<OperationReport, EngineError> {
        match call {
            MutationCallResult::Accepted => {
                let refresh = self.refresh(backend).await;
                let state = self.state.lock().unwrap().clone();
                let outcome = if refresh.fatal.is_some() || !state.devices_are_fresh() {
                    MutationOutcome::Accepted
                } else {
                    match state.device(expectation.device_id) {
                        Some(device)
                            if device.fingerprint == expectation.fingerprint
                                && device.target == Some(expectation.expected_target) =>
                        {
                            MutationOutcome::ObservedApplied
                        }
                        _ => MutationOutcome::Conflict,
                    }
                };
                Ok(self.operation_report(offer_id, outcome, None, None))
            }
            MutationCallResult::ConfirmedFailure(failure) => {
                let _ = self.refresh(backend).await;
                Ok(self.not_applied(offer_id, failure))
            }
            MutationCallResult::OutcomeUnknown(ambiguity) => {
                {
                    let mut guard = self
                        .guard
                        .try_lock()
                        .map_err(|_| EngineError::MutationInProgress)?;
                    let _ = guard.enter_mutation_hold(offer_id, now);
                }
                let _ = self.refresh(backend).await;
                Ok(self.operation_report(
                    offer_id,
                    MutationOutcome::OutcomeUnknown,
                    None,
                    Some(ambiguity),
                ))
            }
        }
    }

    async fn finish_rule_operation<B: UsbGuardBackend + UsbGuardMutationBackend>(
        &self,
        backend: &B,
        offer_id: OfferId,
        rule_id: RuleId,
        _position: usize,
        call: MutationCallResult,
        now: Instant,
    ) -> Result<OperationReport, EngineError> {
        match call {
            MutationCallResult::Accepted => {
                let refresh = self.refresh(backend).await;
                let state = self.state.lock().unwrap().clone();
                let outcome = if refresh.fatal.is_some() || !state.rules_are_fresh() {
                    MutationOutcome::Accepted
                } else if state.rules().iter().any(|rule| rule.id == rule_id) {
                    MutationOutcome::Conflict
                } else {
                    MutationOutcome::RemovedObserved
                };
                Ok(self.operation_report(offer_id, outcome, None, None))
            }
            MutationCallResult::ConfirmedFailure(failure) => {
                let _ = self.refresh(backend).await;
                Ok(self.not_applied(offer_id, failure))
            }
            MutationCallResult::OutcomeUnknown(ambiguity) => {
                {
                    let mut guard = self
                        .guard
                        .try_lock()
                        .map_err(|_| EngineError::MutationInProgress)?;
                    let _ = guard.enter_mutation_hold(offer_id, now);
                }
                let _ = self.refresh(backend).await;
                Ok(self.operation_report(
                    offer_id,
                    MutationOutcome::OutcomeUnknown,
                    None,
                    Some(ambiguity),
                ))
            }
        }
    }

    fn operation_report(
        &self,
        operation_id: OfferId,
        outcome: MutationOutcome,
        failure: Option<MutationFailure>,
        ambiguity: Option<MutationUncertainty>,
    ) -> OperationReport {
        let hold = self.hold();
        let snapshot_revision = self.state.lock().unwrap().snapshot_revision();
        OperationReport {
            operation_id,
            outcome,
            failure,
            ambiguity,
            hold_active: hold.is_some(),
            hold_reconciled: hold.is_some_and(|hold| hold.is_reconciled()),
            snapshot_revision,
        }
    }

    fn not_applied(&self, operation_id: OfferId, failure: MutationFailure) -> OperationReport {
        self.operation_report(
            operation_id,
            MutationOutcome::NotApplied,
            Some(failure),
            None,
        )
    }
}
