use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::domain::action_guard::{
    DeviceAction, MutationHold, MutationOutcome, OfferId, OfferKind, Persistence,
};
use crate::domain::backend::{RawDevice, RawRule};
use crate::domain::engine::{CandidateDevice, OfferSubject, OfferView, OperationReport};
use crate::domain::identity::{ConnectionGeneration, DeviceId, RuleId, SnapshotRevision};
use crate::domain::reject::{RejectAnalysis, RejectImpact};
use crate::domain::rule::{RulePersistence, RuleRecord};
use crate::domain::state::ReadOnlyState;

pub fn ready_state() -> ReadOnlyState {
    let mut state = ReadOnlyState::new(ConnectionGeneration::new(1));
    state.set_connected(ConnectionGeneration::new(1));
    state.replace_devices(vec![
        RawDevice {
            id: DeviceId::new(1),
            rule: "allow id 1d6b:0002 serial \"DEVICE-SERIAL-SECRET\" name \"Keyboard\" \
                   hash \"0123456789abcdef0123456789abcdef\" parent-hash \"PARENT-SECRET\" \
                   via-port \"usb1\""
                .to_owned(),
            metadata: None,
        },
        RawDevice {
            id: DeviceId::new(2),
            rule: "allow id 7777:8888 serial \"OTHER-SERIAL-SECRET\" name \"Storage\" \
                   hash \"11111111111111111111111111111111\""
                .to_owned(),
            metadata: None,
        },
    ]);
    state.replace_rules(vec![RawRule {
        id: RuleId::new(3),
        text: "reject name \"Keyboard\" serial \"RULE-SERIAL-SECRET\" hash \"RULE-HASH-SECRET\""
            .to_owned(),
    }]);
    state.set_implicit_policy_target("block");
    state.set_reject_analysis(clear_analysis());
    state
}

pub fn clear_analysis() -> RejectAnalysis {
    RejectAnalysis {
        impacts: BTreeMap::from([
            (
                DeviceId::new(1),
                RejectImpact::Clear {
                    checked_rule_ids: vec![RuleId::new(3)],
                },
            ),
            (
                DeviceId::new(2),
                RejectImpact::Clear {
                    checked_rule_ids: vec![RuleId::new(3)],
                },
            ),
        ]),
        candidates: BTreeMap::from([(RuleId::new(3), vec![])]),
        failed_rule_ids: vec![],
        unparseable_rule_ids: vec![],
    }
}

pub fn candidate_state() -> ReadOnlyState {
    let mut state = ready_state();
    state.set_reject_analysis(RejectAnalysis {
        impacts: BTreeMap::from([
            (
                DeviceId::new(1),
                RejectImpact::Candidate {
                    rule_ids: vec![RuleId::new(3)],
                },
            ),
            (
                DeviceId::new(2),
                RejectImpact::Candidate {
                    rule_ids: vec![RuleId::new(4)],
                },
            ),
        ]),
        candidates: BTreeMap::from([
            (RuleId::new(3), vec![DeviceId::new(1)]),
            (RuleId::new(4), vec![DeviceId::new(2)]),
        ]),
        failed_rule_ids: vec![],
        unparseable_rule_ids: vec![],
    });
    state
}

pub fn unknown_state() -> ReadOnlyState {
    let mut state = ready_state();
    state.set_reject_analysis(RejectAnalysis {
        impacts: BTreeMap::from([(
            DeviceId::new(1),
            RejectImpact::Unknown {
                rule_ids: vec![RuleId::new(3)],
                reason: "selector probe failed".to_owned(),
            },
        )]),
        candidates: BTreeMap::new(),
        failed_rule_ids: vec![RuleId::new(3)],
        unparseable_rule_ids: vec![],
    });
    state
}

pub fn session_rule_state() -> ReadOnlyState {
    let mut state = ready_state();
    state.replace_rules_for_test(vec![RuleRecord::session_added_for_test(
        RuleId::new(9),
        "allow name \"Keyboard\" serial \"SESSION-RULE-SECRET\"",
        RulePersistence::Temporary,
    )]);
    state.set_reject_analysis(clear_analysis());
    state
}

pub fn device_offer(state: &ReadOnlyState, action: DeviceAction) -> OfferView {
    let device = state.device(DeviceId::new(1)).expect("device 1");
    let analysis = state.reject_analysis().expect("reject analysis");
    OfferView {
        offer: test_offer(
            11,
            OfferKind::Device {
                action,
                persistence: Persistence::Temporary,
            },
            Duration::from_secs(60),
        ),
        subject: OfferSubject::Device {
            device_id: DeviceId::new(1),
            display_label: device.display_label(),
            action,
            persistence: Persistence::Temporary,
            current_target: device.target.expect("device target"),
            reject_impact: analysis
                .impact_for(DeviceId::new(1))
                .expect("impact")
                .clone(),
            reject_candidates: analysis.candidates.clone(),
        },
        connection_generation: state.generation(),
        snapshot_revision: state.snapshot_revision(),
    }
}

pub fn rule_offer(state: &ReadOnlyState) -> OfferView {
    let rule = state.rules().first().expect("session rule");
    OfferView {
        offer: test_offer(12, OfferKind::RuleRemoval, Duration::from_secs(60)),
        subject: OfferSubject::RuleRemoval {
            rule_id: rule.id,
            position: 0,
            candidate_devices: vec![CandidateDevice {
                device_id: DeviceId::new(2),
                current_target: Some(crate::domain::AuthorizationTarget::Allow),
            }],
        },
        connection_generation: state.generation(),
        snapshot_revision: state.snapshot_revision(),
    }
}

pub fn test_offer(
    id: u64,
    kind: OfferKind,
    ttl: Duration,
) -> crate::domain::action_guard::ActionOffer {
    crate::domain::action_guard::ActionOffer::for_test(id, kind, Instant::now() + ttl)
}

pub fn report(outcome: MutationOutcome, snapshot_revision: u64) -> OperationReport {
    OperationReport {
        operation_id: OfferId::new(11),
        outcome,
        failure: None,
        ambiguity: None,
        hold_active: outcome == MutationOutcome::OutcomeUnknown,
        hold_reconciled: outcome == MutationOutcome::OutcomeUnknown,
        snapshot_revision: SnapshotRevision::new(snapshot_revision),
    }
}

pub fn hold(reconciled: bool) -> MutationHold {
    MutationHold::for_test(OfferId::new(11), SnapshotRevision::new(10), reconciled)
}
