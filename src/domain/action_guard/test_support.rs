use std::collections::BTreeMap;
use std::time::Instant;

use crate::domain::backend::{BackendEvent, RawDevice};
use crate::domain::identity::{ConnectionGeneration, DeviceId, RuleId};
use crate::domain::reject::{RejectAnalysis, RejectImpact};
use crate::domain::rule::{RulePersistence, RuleRecord};
use crate::domain::state::ReadOnlyState;

use super::device::{DeviceAction, DeviceHandle, Persistence};
use super::guard::ActionGuard;
use super::offer::OfferId;

pub(super) fn raw_device(id: u32) -> RawDevice {
    RawDevice {
        id: DeviceId::new(id),
        rule: format!("allow id 1:2 serial \"SECRET-{id}\" name \"Keyboard\""),
        metadata: None,
    }
}

pub(super) fn clear_analysis(ids: &[DeviceId]) -> RejectAnalysis {
    let impacts = ids
        .iter()
        .map(|id| {
            (
                *id,
                RejectImpact::Clear {
                    checked_rule_ids: Vec::new(),
                },
            )
        })
        .collect();
    RejectAnalysis {
        impacts,
        ..RejectAnalysis::default()
    }
}

pub(super) fn ready_state() -> ReadOnlyState {
    let mut state = ReadOnlyState::new(ConnectionGeneration::new(0));
    state.set_connected(ConnectionGeneration::new(1));
    state.replace_devices(vec![raw_device(1)]);
    state.replace_rules(Vec::new());
    state.set_implicit_policy_target("block");
    state.set_reject_analysis(clear_analysis(&[DeviceId::new(1)]));
    state
}

pub(super) fn ready_state_with_analysis(
    impact: RejectImpact,
    failed_rule_ids: Vec<RuleId>,
) -> ReadOnlyState {
    let mut state = ready_state();
    let analysis = RejectAnalysis {
        impacts: BTreeMap::from([(DeviceId::new(1), impact)]),
        failed_rule_ids,
        ..RejectAnalysis::default()
    };
    state.set_reject_analysis(analysis);
    state
}

pub(super) fn ready_state_with_rules(rules: Vec<RuleRecord>) -> ReadOnlyState {
    let mut state = ReadOnlyState::new(ConnectionGeneration::new(0));
    state.set_connected(ConnectionGeneration::new(1));
    state.replace_devices(vec![raw_device(1)]);
    state.replace_rules_for_test(rules);
    state.set_implicit_policy_target("block");
    state.set_reject_analysis(RejectAnalysis::default());
    state
}

pub(super) fn session_rule(id: RuleId, raw_text: &str, persistence: RulePersistence) -> RuleRecord {
    RuleRecord::session_added_for_test(id, raw_text, persistence)
}

pub(super) fn refresh_all(state: &mut ReadOnlyState) {
    state.replace_devices(vec![raw_device(1)]);
    state.replace_rules(Vec::new());
    state.set_implicit_policy_target("block");
    state.set_reject_analysis(clear_analysis(&[DeviceId::new(1)]));
}

pub(super) fn device_handle(state: &ReadOnlyState) -> DeviceHandle {
    DeviceHandle::from_state(state, DeviceId::new(1)).expect("test device has a target")
}

pub(super) fn request_block(
    guard: &mut ActionGuard,
    state: &ReadOnlyState,
    now: Instant,
) -> OfferId {
    let handle = device_handle(state);
    guard
        .request_device_offer(
            state,
            &handle,
            DeviceAction::Block,
            Persistence::Temporary,
            now,
        )
        .expect("ready test state accepts a temporary block offer")
        .id()
}

pub(super) fn verified_operation_id(
    guard: &mut ActionGuard,
    state: &ReadOnlyState,
    now: Instant,
) -> OfferId {
    let offer_id = request_block(guard, state, now);
    let intent = guard
        .confirm_device_offer(state, offer_id, now)
        .expect("fresh offer confirms");
    let target = intent.verify(state, now).expect("unchanged state verifies");
    target.into_parts().operation_id
}

pub(super) fn invalidate(state: &mut ReadOnlyState, kind: u32) {
    match kind {
        0 => state.record_event(BackendEvent::ExceptionMessage {
            context: "test".to_owned(),
            object: "state".to_owned(),
            reason: "invalidate".to_owned(),
        }),
        1 => state.set_connected(ConnectionGeneration::new(2)),
        2 => state.set_disconnected("test disconnect"),
        3 => state.replace_devices(vec![raw_device(1)]),
        4 => state.replace_rules(Vec::new()),
        5 => state.set_implicit_policy_target("allow"),
        6 => state.set_reject_analysis(clear_analysis(&[DeviceId::new(1)])),
        7 => state.set_error("parameter read failed"),
        _ => unreachable!(),
    }
}

pub(super) fn changed_state_must_be_stale(state: &mut ReadOnlyState) {
    state.record_event(BackendEvent::ExceptionMessage {
        context: "test".to_owned(),
        object: "state".to_owned(),
        reason: "stale".to_owned(),
    });
}
