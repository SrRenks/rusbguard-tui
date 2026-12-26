use std::time::Instant;

use crate::domain::backend::BackendEvent;
use crate::domain::device::AuthorizationTarget;
use crate::domain::identity::{ConnectionGeneration, DeviceId, RuleId};
use crate::domain::reject::{RejectAnalysis, RejectImpact};

use super::ActionGuard;
use super::device::{ActionBasis, DeviceAction, Persistence};
use super::offer::{GuardError, OfferKind};
use super::rule::RuleHandle;
use super::test_support::*;

#[test]
fn existing_rules_without_session_provenance_cannot_be_removed() {
    let state = ready_state_with_rules(vec![crate::domain::RuleRecord::parse(
        RuleId::new(1),
        "allow name \"Keyboard\"",
    )]);
    let handle = RuleHandle::from_state(&state, 0).unwrap();
    assert!(!handle.provenance().is_session_added());
    let mut guard = ActionGuard::new();
    assert_eq!(
        guard
            .request_rule_removal_offer(&state, &handle, Instant::now())
            .err(),
        Some(GuardError::RuleProvenanceUnknown)
    );
}

#[test]
fn session_rule_removal_is_single_use_and_redacts_raw_text() {
    let state = ready_state_with_rules(vec![session_rule(
        RuleId::new(1),
        "allow id 1:2 serial \"SECRET\" hash \"HASHTOKEN\" name \"Keyboard\"",
        crate::domain::RulePersistence::Temporary,
    )]);
    let handle = RuleHandle::from_state(&state, 0).unwrap();
    assert!(!format!("{handle:?}").contains("SECRET"));
    assert!(!format!("{handle:?}").contains("HASHTOKEN"));
    let mut guard = ActionGuard::new();
    let now = Instant::now();
    let offer = guard
        .request_rule_removal_offer(&state, &handle, now)
        .unwrap();
    assert_eq!(offer.kind(), OfferKind::RuleRemoval);
    assert_eq!(
        guard.confirm_device_offer(&state, offer.id(), now).err(),
        Some(GuardError::OfferKindMismatch)
    );
    let intent = guard
        .confirm_rule_removal_offer(&state, offer.id(), now)
        .unwrap();
    assert_eq!(intent.rule_id(), RuleId::new(1));
    assert!(!format!("{intent:?}").contains("SECRET"));
    let target = intent.verify(&state, now).unwrap();
    assert!(!format!("{target:?}").contains("SECRET"));
    assert!(!format!("{target:?}").contains("HASHTOKEN"));
    let parts = target.into_parts();
    assert_eq!(parts.rule_id, RuleId::new(1));
    assert_eq!(parts.position, 0);
    assert_eq!(parts.operation_id, offer.id());
    assert_eq!(parts.connection_generation, ConnectionGeneration::new(1));
    assert!(parts.provenance.is_session_added());
}

#[test]
fn rule_removal_requires_exact_identity_and_complete_analysis() {
    let rule_a = session_rule(
        RuleId::new(1),
        "allow name \"Keyboard\"",
        crate::domain::RulePersistence::Temporary,
    );
    let rule_b = session_rule(
        RuleId::new(1),
        "block id 1:2 name \"Keyboard\"",
        crate::domain::RulePersistence::Temporary,
    );
    let state_a = ready_state_with_rules(vec![rule_a]);
    let state_b = ready_state_with_rules(vec![rule_b]);
    assert_eq!(state_a.snapshot_revision(), state_b.snapshot_revision());
    let handle = RuleHandle::from_state(&state_a, 0).unwrap();
    let mut guard = ActionGuard::new();
    assert_eq!(
        guard
            .request_rule_removal_offer(&state_b, &handle, Instant::now())
            .err(),
        Some(GuardError::RuleChanged)
    );

    let mut failed_probe = ready_state_with_rules(vec![session_rule(
        RuleId::new(1),
        "allow name \"Keyboard\"",
        crate::domain::RulePersistence::Temporary,
    )]);
    failed_probe.set_reject_analysis(RejectAnalysis {
        failed_rule_ids: vec![RuleId::new(9)],
        ..RejectAnalysis::default()
    });
    let handle = RuleHandle::from_state(&failed_probe, 0).unwrap();
    assert_eq!(
        guard
            .request_rule_removal_offer(&failed_probe, &handle, Instant::now())
            .err(),
        Some(GuardError::RuleAnalysisUnavailable)
    );

    let mut unparseable = ready_state_with_rules(vec![session_rule(
        RuleId::new(1),
        "permit id 1:2",
        crate::domain::RulePersistence::Temporary,
    )]);
    let handle = RuleHandle::from_state(&unparseable, 0).unwrap();
    assert_eq!(
        guard
            .request_rule_removal_offer(&unparseable, &handle, Instant::now())
            .err(),
        Some(GuardError::RuleNotEligible)
    );

    unparseable.set_connected(ConnectionGeneration::new(2));
    let handle = RuleHandle::from_state(&unparseable, 0).unwrap();
    assert_eq!(
        guard
            .request_rule_removal_offer(&unparseable, &handle, Instant::now())
            .err(),
        Some(GuardError::StateNotReady)
    );
}

#[test]
fn confirmed_rule_removal_is_invalidated_by_rule_or_state_change() {
    let mut state = ready_state_with_rules(vec![session_rule(
        RuleId::new(1),
        "allow name \"Keyboard\"",
        crate::domain::RulePersistence::Temporary,
    )]);
    let handle = RuleHandle::from_state(&state, 0).unwrap();
    let mut guard = ActionGuard::new();
    let now = Instant::now();
    let offer = guard
        .request_rule_removal_offer(&state, &handle, now)
        .unwrap();
    let intent = guard
        .confirm_rule_removal_offer(&state, offer.id(), now)
        .unwrap();
    state.replace_rules_for_test(vec![session_rule(
        RuleId::new(1),
        "allow name \"Keyboard\"",
        crate::domain::RulePersistence::Temporary,
    )]);
    state.set_reject_analysis(RejectAnalysis::default());
    assert!(state.is_mutation_ready());
    assert!(intent.verify(&state, now).is_err());
    let handle = RuleHandle::from_state(&state, 0).unwrap();
    assert!(
        guard
            .request_rule_removal_offer(&state, &handle, now)
            .is_ok()
    );
}

#[test]
fn domain_debug_output_redacts_serial_hash_and_raw_rule_text() {
    let state = ready_state();
    assert!(!format!("{state:?}").contains("SECRET"));
    assert!(!format!("{:?}", state.device(DeviceId::new(1)).unwrap()).contains("SECRET"));
    let handle = device_handle(&state);
    assert!(!format!("{handle:?}").contains("SECRET"));
    let basis = ActionBasis::new(
        handle,
        DeviceAction::Block,
        Persistence::Temporary,
        "block".to_owned(),
        RejectAnalysis::default(),
        RejectImpact::Unknown {
            rule_ids: Vec::new(),
            reason: "test".to_owned(),
        },
    );
    assert!(!format!("{basis:?}").contains("SECRET"));

    let mut with_event = ready_state();
    with_event.record_event(BackendEvent::ExceptionMessage {
        context: "test".to_owned(),
        object: "SECRET".to_owned(),
        reason: "SECRET".to_owned(),
    });
    assert!(
        !format!(
            "{:?}",
            BackendEvent::DevicePresenceChanged {
                id: DeviceId::new(1),
                event: crate::domain::backend::DeviceEventKind::Present,
                target: AuthorizationTarget::Allow,
                device_rule: "allow id 1:2 serial \"SECRET\"".to_owned(),
                attributes: std::collections::BTreeMap::from([(
                    "serial".to_owned(),
                    "SECRET".to_owned(),
                )]),
            }
        )
        .contains("SECRET")
    );
    assert!(!format!("{with_event:?}").contains("SECRET"));
    assert!(!format!("{:?}", with_event.events().back().unwrap()).contains("SECRET"));
}
