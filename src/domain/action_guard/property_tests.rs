use std::time::Instant;

use crate::domain::backend::BackendEvent;
use crate::domain::identity::{ConnectionGeneration, DeviceId, RuleId};
use crate::domain::reject::RejectImpact;
use crate::domain::state::ReadOnlyState;

use super::device::{DeviceAction, Persistence};
use super::guard::ActionGuard;
use super::test_support::*;

fn next(seed: &mut u64) -> u64 {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    *seed >> 32
}

fn apply_random_invalidation(state: &mut ReadOnlyState, kind: u64) {
    match kind % 8 {
        0 => state.record_event(BackendEvent::ExceptionMessage {
            context: "property".to_owned(),
            object: "state".to_owned(),
            reason: "invalidate".to_owned(),
        }),
        1 => state.set_connected(ConnectionGeneration::new(2)),
        2 => state.set_disconnected("property disconnect"),
        3 => state.replace_devices(vec![raw_device(1)]),
        4 => state.replace_rules(Vec::new()),
        5 => state.set_implicit_policy_target("allow"),
        6 => state.set_reject_analysis(clear_analysis(&[DeviceId::new(1)])),
        7 => state.set_error("property parameter failure"),
        _ => unreachable!(),
    }
}

#[test]
fn property_any_invalidation_sequence_blocks_pending_confirmation() {
    let mut seed = 0x5eed_cafe_u64;
    for case in 0..128u64 {
        let mut state = ready_state();
        let mut guard = ActionGuard::new();
        let now = Instant::now();
        let offer = request_block(&mut guard, &state, now);
        let steps = next(&mut seed) % 5;
        let mut previous_revision = state.snapshot_revision();
        for _ in 0..steps {
            let kind = next(&mut seed);
            apply_random_invalidation(&mut state, kind);
            assert!(state.snapshot_revision() > previous_revision);
            previous_revision = state.snapshot_revision();
        }
        if steps == 0 {
            apply_random_invalidation(&mut state, case);
        }
        assert_eq!(
            guard.confirm_device_offer(&state, offer, now).err(),
            Some(super::GuardError::OfferInvalidated),
            "case {case}"
        );
    }
}

#[test]
fn property_stale_device_handles_never_start_an_offer() {
    let mut seed = 0x1234_5678_9abc_def0_u64;
    for case in 0..128u64 {
        let mut state = ready_state();
        let handle = device_handle(&state);
        let mut guard = ActionGuard::new();
        let kind = next(&mut seed) % 8;
        apply_random_invalidation(&mut state, kind);
        let now = Instant::now();
        let result = guard.request_device_offer(
            &state,
            &handle,
            DeviceAction::Block,
            Persistence::Temporary,
            now,
        );
        assert!(result.is_err(), "case {case}");
    }
}

#[test]
fn property_allow_is_fail_closed_and_block_remains_available() {
    let impacts = [
        RejectImpact::Clear {
            checked_rule_ids: Vec::new(),
        },
        RejectImpact::Candidate {
            rule_ids: vec![RuleId::new(2)],
        },
        RejectImpact::Unknown {
            rule_ids: vec![RuleId::new(3)],
            reason: "probe failed".to_owned(),
        },
    ];
    let now = Instant::now();
    for failed in [false, true] {
        for impact in &impacts {
            let state = ready_state_with_analysis(
                impact.clone(),
                if failed {
                    vec![RuleId::new(9)]
                } else {
                    Vec::new()
                },
            );
            let handle = device_handle(&state);
            let mut guard = ActionGuard::new();
            let allow = guard.request_device_offer(
                &state,
                &handle,
                DeviceAction::Allow,
                Persistence::Temporary,
                now,
            );
            let expected_allow = !failed && matches!(impact, RejectImpact::Clear { .. });
            assert_eq!(allow.is_ok(), expected_allow);
            let block = guard.request_device_offer(
                &state,
                &handle,
                DeviceAction::Block,
                Persistence::Temporary,
                now,
            );
            assert!(block.is_ok());
        }
    }
}
