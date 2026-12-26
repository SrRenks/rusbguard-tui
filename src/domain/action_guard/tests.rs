use std::time::{Duration, Instant};

use crate::domain::backend::BackendEvent;
use crate::domain::identity::{ConnectionGeneration, DeviceId, RuleId};
use crate::domain::reject::{RejectAnalysis, RejectImpact};

use super::ActionGuard;
use super::device::PersistenceCapability;
use super::device::{DeviceAction, Persistence};
use super::guard::CONFIRMATION_TTL;
use super::offer::{GuardError, MutationHold, OfferId, OfferKind};
use super::test_support::*;

#[test]
fn device_offer_binds_fields_and_yields_one_single_use_target() {
    let state = ready_state();
    let mut guard = ActionGuard::new();
    let now = Instant::now();
    let handle = device_handle(&state);
    let offer = guard
        .request_device_offer(
            &state,
            &handle,
            DeviceAction::Block,
            Persistence::Temporary,
            now,
        )
        .unwrap();
    assert_eq!(
        offer.kind(),
        OfferKind::Device {
            action: DeviceAction::Block,
            persistence: Persistence::Temporary,
        }
    );
    assert_eq!(offer.expires_at(), now + CONFIRMATION_TTL);
    let intent = guard
        .confirm_device_offer(&state, offer.id(), now + Duration::from_secs(1))
        .unwrap();
    assert_eq!(intent.device_id(), DeviceId::new(1));
    assert_eq!(intent.connection_generation(), ConnectionGeneration::new(1));
    assert_eq!(intent.action(), DeviceAction::Block);
    assert_eq!(intent.persistence(), Persistence::Temporary);
    assert!(!format!("{intent:?}").contains("SECRET"));
    let target = intent.verify(&state, now + Duration::from_secs(2)).unwrap();
    assert!(!format!("{target:?}").contains("SECRET"));
    let parts = target.into_parts();
    assert_eq!(parts.operation_id, offer.id());
    assert_eq!(parts.device_id, DeviceId::new(1));
    assert_eq!(parts.connection_generation, ConnectionGeneration::new(1));
    assert_eq!(parts.action, DeviceAction::Block);
    assert_eq!(parts.persistence, Persistence::Temporary);
    assert_eq!(parts.fingerprint.serial.as_deref(), Some("SECRET-1"));

    let second = guard
        .request_device_offer(
            &state,
            &handle,
            DeviceAction::Block,
            Persistence::Temporary,
            now,
        )
        .unwrap();
    assert!(second.id().get() > offer.id().get());
}

#[test]
fn permanent_device_actions_and_reject_actions_are_disabled() {
    assert!(PersistenceCapability::current().allows(Persistence::Temporary));
    assert!(!PersistenceCapability::current().allows(Persistence::Permanent));
    let state = ready_state();
    let mut guard = ActionGuard::new();
    let now = Instant::now();
    let handle = device_handle(&state);
    assert_eq!(
        guard
            .request_device_offer(
                &state,
                &handle,
                DeviceAction::Allow,
                Persistence::Permanent,
                now,
            )
            .err(),
        Some(GuardError::PermanentActionsUnavailable)
    );
    assert_eq!(
        guard
            .request_device_offer(
                &state,
                &handle,
                DeviceAction::Reject,
                Persistence::Temporary,
                now,
            )
            .err(),
        Some(GuardError::UnsupportedAction)
    );
}

#[test]
fn allow_requires_clear_impact_and_all_probes_while_block_remains_available() {
    let now = Instant::now();
    let clear = RejectImpact::Clear {
        checked_rule_ids: Vec::new(),
    };
    let candidate = RejectImpact::Candidate {
        rule_ids: vec![RuleId::new(2)],
    };
    let unknown = RejectImpact::Unknown {
        rule_ids: vec![RuleId::new(3)],
        reason: "probe failed".to_owned(),
    };
    for impact in [clear.clone(), candidate.clone(), unknown.clone()] {
        let state = ready_state_with_analysis(impact, Vec::new());
        let handle = device_handle(&state);
        let mut guard = ActionGuard::new();
        let allow = guard.request_device_offer(
            &state,
            &handle,
            DeviceAction::Allow,
            Persistence::Temporary,
            now,
        );
        if matches!(
            state
                .reject_analysis()
                .unwrap()
                .impact_for(DeviceId::new(1)),
            Some(RejectImpact::Clear { .. })
        ) {
            assert!(allow.is_ok());
        } else {
            assert_eq!(allow.err(), Some(GuardError::AllowNotPermitted));
        }
        let block = guard.request_device_offer(
            &state,
            &handle,
            DeviceAction::Block,
            Persistence::Temporary,
            now,
        );
        assert!(block.is_ok());
    }

    let mut failed_clear = ready_state();
    let mut analysis = clear_analysis(&[DeviceId::new(1)]);
    analysis.failed_rule_ids.push(RuleId::new(8));
    failed_clear.set_reject_analysis(analysis);
    let handle = device_handle(&failed_clear);
    let mut guard = ActionGuard::new();
    assert_eq!(
        guard
            .request_device_offer(
                &failed_clear,
                &handle,
                DeviceAction::Allow,
                Persistence::Temporary,
                now,
            )
            .err(),
        Some(GuardError::AllowNotPermitted)
    );
    assert!(
        guard
            .request_device_offer(
                &failed_clear,
                &handle,
                DeviceAction::Block,
                Persistence::Temporary,
                now,
            )
            .is_ok()
    );

    let mut incomplete = ready_state();
    incomplete.set_reject_analysis(RejectAnalysis::default());
    let handle = device_handle(&incomplete);
    assert_eq!(
        guard
            .request_device_offer(
                &incomplete,
                &handle,
                DeviceAction::Block,
                Persistence::Temporary,
                now,
            )
            .err(),
        Some(GuardError::StateNotReady)
    );
}

#[test]
fn stale_handles_and_incomplete_states_are_rejected() {
    let mut state = ready_state();
    let old_handle = device_handle(&state);
    refresh_all(&mut state);
    let mut guard = ActionGuard::new();
    let now = Instant::now();
    assert_eq!(
        guard
            .request_device_offer(
                &state,
                &old_handle,
                DeviceAction::Block,
                Persistence::Temporary,
                now,
            )
            .err(),
        Some(GuardError::DeviceChanged)
    );

    let handle = device_handle(&state);
    state.set_disconnected("test disconnect");
    assert_eq!(
        guard
            .request_device_offer(
                &state,
                &handle,
                DeviceAction::Block,
                Persistence::Temporary,
                now,
            )
            .err(),
        Some(GuardError::StateNotReady)
    );

    state = ready_state();
    state.set_error("parameter read failed");
    assert!(!state.parameter_is_fresh());
    let handle = device_handle(&state);
    assert_eq!(
        guard
            .request_device_offer(
                &state,
                &handle,
                DeviceAction::Block,
                Persistence::Temporary,
                now,
            )
            .err(),
        Some(GuardError::StateNotReady)
    );
}

#[test]
fn offer_and_confirmation_expire_at_sixty_seconds() {
    let state = ready_state();
    let mut guard = ActionGuard::new();
    let now = Instant::now();
    let first = request_block(&mut guard, &state, now);
    assert_eq!(
        guard
            .confirm_device_offer(&state, first, now + Duration::from_secs(60))
            .err(),
        Some(GuardError::OfferExpired)
    );
    assert!(guard.confirm_device_offer(&state, first, now).is_err());

    let second = request_block(&mut guard, &state, now);
    let intent = guard
        .confirm_device_offer(&state, second, now + Duration::from_secs(59))
        .unwrap();
    assert_eq!(
        intent.verify(&state, now + Duration::from_secs(60)).err(),
        Some(GuardError::OfferExpired)
    );
}

#[test]
fn newer_offer_supersedes_the_active_offer() {
    let state = ready_state();
    let mut guard = ActionGuard::new();
    let now = Instant::now();
    let first = request_block(&mut guard, &state, now);
    let second = request_block(&mut guard, &state, now);
    assert_ne!(first, second);
    assert_eq!(
        guard.confirm_device_offer(&state, first, now).err(),
        Some(GuardError::OfferNotFound)
    );
    assert!(guard.confirm_device_offer(&state, second, now).is_ok());
}

#[test]
fn confirmation_is_invalidated_by_every_state_or_generation_change() {
    let now = Instant::now();
    for kind in 0..8 {
        let mut state = ready_state();
        let mut guard = ActionGuard::new();
        let offer = request_block(&mut guard, &state, now);
        invalidate(&mut state, kind);
        assert_eq!(
            guard.confirm_device_offer(&state, offer, now).err(),
            Some(GuardError::OfferInvalidated),
            "invalidation kind {kind}"
        );
    }
}

#[test]
fn verification_is_invalidated_after_confirmation() {
    let now = Instant::now();
    let mut state = ready_state();
    let mut guard = ActionGuard::new();
    let offer = request_block(&mut guard, &state, now);
    let intent = guard.confirm_device_offer(&state, offer, now).unwrap();
    state.record_event(BackendEvent::ExceptionMessage {
        context: "test".to_owned(),
        object: "device".to_owned(),
        reason: "SECRET".to_owned(),
    });
    assert!(matches!(
        intent.verify(&state, now),
        Err(GuardError::StateNotReady)
    ));
    refresh_all(&mut state);
    assert!(state.is_mutation_ready());
    let handle = device_handle(&state);
    assert!(
        guard
            .request_device_offer(
                &state,
                &handle,
                DeviceAction::Block,
                Persistence::Temporary,
                now,
            )
            .is_ok()
    );
}

#[test]
fn wrong_confirmation_kind_does_not_consume_the_offer() {
    let state = ready_state();
    let mut guard = ActionGuard::new();
    let now = Instant::now();
    let offer = request_block(&mut guard, &state, now);
    assert_eq!(
        guard.confirm_rule_removal_offer(&state, offer, now).err(),
        Some(GuardError::OfferKindMismatch)
    );
    assert!(guard.confirm_device_offer(&state, offer, now).is_ok());
}

#[test]
fn unknown_outcome_hold_blocks_until_reconciled_and_acknowledged() {
    let mut state = ready_state();
    let mut guard = ActionGuard::new();
    let now = Instant::now();
    let operation_id = verified_operation_id(&mut guard, &state, now);
    guard.enter_mutation_hold(operation_id, now).unwrap();
    assert!(guard.hold().is_some());
    assert!(!guard.hold().unwrap().is_reconciled());
    let handle = device_handle(&state);
    assert!(matches!(
        guard.request_device_offer(
            &state,
            &handle,
            DeviceAction::Block,
            Persistence::Temporary,
            now,
        ),
        Err(GuardError::MutationHoldActive)
    ));
    assert!(matches!(
        guard.confirm_device_offer(&state, operation_id, now),
        Err(GuardError::MutationHoldActive)
    ));
    assert_eq!(guard.acknowledge_hold(), Err(GuardError::HoldNotReconciled));
    assert_eq!(
        guard.mark_hold_reconciled(&state),
        Err(GuardError::ReconciliationRequired)
    );

    changed_state_must_be_stale(&mut state);
    assert_eq!(
        guard.mark_hold_reconciled(&state),
        Err(GuardError::StateNotReady)
    );
    refresh_all(&mut state);
    guard.mark_hold_reconciled(&state).unwrap();
    assert!(guard.hold().unwrap().is_reconciled());
    assert!(guard.hold().is_some());
    let handle = device_handle(&state);
    assert!(matches!(
        guard.request_device_offer(
            &state,
            &handle,
            DeviceAction::Block,
            Persistence::Temporary,
            now,
        ),
        Err(GuardError::MutationHoldActive)
    ));
    guard.acknowledge_hold().unwrap();
    assert!(guard.hold().is_none());
    assert!(
        guard
            .request_device_offer(
                &state,
                &handle,
                DeviceAction::Block,
                Persistence::Temporary,
                now,
            )
            .is_ok()
    );
}

#[test]
fn hold_requires_a_matching_verified_operation_and_explicit_ack() {
    let state = ready_state();
    let mut guard = ActionGuard::new();
    let now = Instant::now();
    assert_eq!(
        guard.enter_mutation_hold(OfferId::new(1), now),
        Err(GuardError::NoVerifiedOperation)
    );
    assert_eq!(
        guard.mark_hold_reconciled(&state),
        Err(GuardError::NoMutationHold)
    );
    assert_eq!(guard.acknowledge_hold(), Err(GuardError::NoMutationHold));

    let operation_id = verified_operation_id(&mut guard, &state, now);
    assert_eq!(
        guard.enter_mutation_hold(OfferId::new(operation_id.get() + 1), now),
        Err(GuardError::NoVerifiedOperation)
    );
    guard.enter_mutation_hold(operation_id, now).unwrap();
    assert_eq!(
        guard.enter_mutation_hold(operation_id, now),
        Err(GuardError::HoldAlreadyActive)
    );
    let hold: &MutationHold = guard.hold().unwrap();
    assert_eq!(hold.operation_id(), operation_id);
    assert_eq!(hold.generation(), ConnectionGeneration::new(1));
    assert_eq!(hold.since(), now);
}
