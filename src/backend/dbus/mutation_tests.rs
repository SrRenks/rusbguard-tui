use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::domain::action_guard::{
    ActionGuard, DeviceAction, DeviceHandle, GuardError, Persistence, RuleHandle,
};
use crate::domain::backend::{
    MutationCallResult, MutationFailure, MutationUncertainty, RawDevice, RawRule, UsbGuardBackend,
    UsbGuardMutationBackend,
};
use crate::domain::identity::{ConnectionGeneration, DeviceId, RuleId};
use crate::domain::reject::{RejectAnalysis, RejectImpact};
use crate::domain::rule::{RulePersistence, RuleRecord};
use crate::domain::state::ReadOnlyState;

use super::mutation_fixture::{
    DeviceCall, FakeState, Mode, ObservedFlags, RuleCall, TestBus, start_fake,
};
use super::{DbusBackend, MUTATION_TIMEOUT};

fn raw_device() -> RawDevice {
    RawDevice {
        id: DeviceId::new(1),
        rule: "allow id 1:2 serial \"SERIAL-TEST\" name \"Keyboard\"".to_owned(),
        metadata: None,
    }
}

fn ready_device_state() -> ReadOnlyState {
    let mut state = ReadOnlyState::new(ConnectionGeneration::new(0));
    state.set_connected(ConnectionGeneration::new(1));
    state.replace_devices(vec![raw_device()]);
    state.replace_rules(Vec::new());
    state.set_implicit_policy_target("block");
    let mut analysis = RejectAnalysis::default();
    analysis.impacts.insert(
        DeviceId::new(1),
        RejectImpact::Clear {
            checked_rule_ids: Vec::new(),
        },
    );
    state.set_reject_analysis(analysis);
    state
}

fn ready_session_rule_state() -> ReadOnlyState {
    let rule = RuleRecord::session_added_for_test(
        RuleId::new(7),
        "allow id 1:2 name \"Keyboard\"",
        RulePersistence::Temporary,
    );
    let mut state = ReadOnlyState::new(ConnectionGeneration::new(0));
    state.set_connected(ConnectionGeneration::new(1));
    state.replace_devices(vec![raw_device()]);
    state.replace_rules_for_test(vec![rule]);
    state.set_implicit_policy_target("block");
    state.set_reject_analysis(RejectAnalysis::default());
    state
}

fn ready_existing_rule_state() -> ReadOnlyState {
    let mut state = ReadOnlyState::new(ConnectionGeneration::new(0));
    state.set_connected(ConnectionGeneration::new(1));
    state.replace_devices(vec![raw_device()]);
    state.replace_rules(vec![RawRule {
        id: RuleId::new(7),
        text: "allow id 1:2 name \"Keyboard\"".to_owned(),
    }]);
    state.set_implicit_policy_target("block");
    state.set_reject_analysis(RejectAnalysis::default());
    state
}

async fn connected_backend(address: &str, timeout: Duration) -> DbusBackend {
    DbusBackend::connect_address_with_mutation_timeout(address, timeout)
        .await
        .unwrap()
}

#[tokio::test]
async fn temporary_device_mutations_forward_exact_arguments_and_flags() {
    let bus = TestBus::start();
    let fake = Arc::new(FakeState::default());
    let _server = start_fake(&bus.address, Arc::clone(&fake)).await;
    let backend = connected_backend(&bus.address, Duration::from_secs(1)).await;

    for (action, expected_target) in [(DeviceAction::Allow, 0u32), (DeviceAction::Block, 1u32)] {
        let state = ready_device_state();
        let handle = DeviceHandle::from_state(&state, DeviceId::new(1)).unwrap();
        let mut guard = ActionGuard::new();
        let now = Instant::now();
        let offer = guard
            .request_device_offer(&state, &handle, action, Persistence::Temporary, now)
            .unwrap();
        let intent = guard.confirm_device_offer(&state, offer.id(), now).unwrap();
        let target = intent.verify(&state, now).unwrap();
        let result = backend.apply_temporary_device_policy(target).await;
        assert_eq!(result, MutationCallResult::Accepted);
        let call = *fake.device_calls.lock().unwrap().last().unwrap();
        assert_eq!(
            call,
            DeviceCall {
                id: 1,
                target: expected_target,
                permanent: false,
                flags: ObservedFlags::mutation(),
            }
        );
    }
    assert_eq!(fake.device_call_count(), 2);
    assert_eq!(fake.rule_call_count(), 0);
}

#[tokio::test]
async fn rule_removal_forwards_exact_rule_id_and_flags() {
    let bus = TestBus::start();
    let fake = Arc::new(FakeState::default());
    let _server = start_fake(&bus.address, Arc::clone(&fake)).await;
    let backend = connected_backend(&bus.address, Duration::from_secs(1)).await;
    let state = ready_session_rule_state();
    let handle = RuleHandle::from_state(&state, 0).unwrap();
    let mut guard = ActionGuard::new();
    let now = Instant::now();
    let offer = guard
        .request_rule_removal_offer(&state, &handle, now)
        .unwrap();
    let intent = guard
        .confirm_rule_removal_offer(&state, offer.id(), now)
        .unwrap();
    let target = intent.verify(&state, now).unwrap();
    let result = backend.remove_rule(target).await;
    assert_eq!(result, MutationCallResult::Accepted);
    let call = *fake.rule_calls.lock().unwrap().last().unwrap();
    assert_eq!(
        call,
        RuleCall {
            id: 7,
            flags: ObservedFlags::mutation(),
        }
    );
    assert_eq!(fake.rule_call_count(), 1);
    assert_eq!(fake.device_call_count(), 0);
}

#[tokio::test]
async fn read_calls_keep_activation_flags_unset() {
    let bus = TestBus::start();
    let fake = Arc::new(FakeState::default());
    let _server = start_fake(&bus.address, Arc::clone(&fake)).await;
    let backend = connected_backend(&bus.address, Duration::from_secs(1)).await;
    backend
        .list_devices(&crate::domain::backend::DeviceQuery::All)
        .await
        .unwrap();
    backend.list_rules("").await.unwrap();
    backend.get_parameter("ImplicitPolicyTarget").await.unwrap();
    let flags = fake.read_flags.lock().unwrap();
    assert!(flags.len() >= 3);
    assert!(flags.iter().all(|flags| *flags == ObservedFlags::none()));
}

#[tokio::test]
async fn explicit_errors_and_access_denial_are_confirmed_failures() {
    let bus = TestBus::start();
    let fake = Arc::new(FakeState::default());
    let _server = start_fake(&bus.address, Arc::clone(&fake)).await;
    let backend = connected_backend(&bus.address, Duration::from_secs(1)).await;

    for mode in [Mode::AccessDenied, Mode::Failed] {
        fake.set_device_mode(mode);
        let state = ready_device_state();
        let handle = DeviceHandle::from_state(&state, DeviceId::new(1)).unwrap();
        let mut guard = ActionGuard::new();
        let now = Instant::now();
        let offer = guard
            .request_device_offer(
                &state,
                &handle,
                DeviceAction::Allow,
                Persistence::Temporary,
                now,
            )
            .unwrap();
        let intent = guard.confirm_device_offer(&state, offer.id(), now).unwrap();
        let target = intent.verify(&state, now).unwrap();
        let result = backend.apply_temporary_device_policy(target).await;
        match (mode, &result) {
            (
                Mode::AccessDenied,
                MutationCallResult::ConfirmedFailure(MutationFailure::PermissionDenied(_)),
            ) => {}
            (Mode::Failed, MutationCallResult::ConfirmedFailure(MutationFailure::Rejected(_))) => {}
            other => panic!("unexpected device error classification: {other:?}"),
        }
        assert_eq!(
            result.operation_outcome(),
            crate::domain::action_guard::MutationOutcome::NotApplied
        );
    }

    for mode in [Mode::AccessDenied, Mode::Failed] {
        fake.set_rule_mode(mode);
        let state = ready_session_rule_state();
        let handle = RuleHandle::from_state(&state, 0).unwrap();
        let mut guard = ActionGuard::new();
        let now = Instant::now();
        let offer = guard
            .request_rule_removal_offer(&state, &handle, now)
            .unwrap();
        let intent = guard
            .confirm_rule_removal_offer(&state, offer.id(), now)
            .unwrap();
        let target = intent.verify(&state, now).unwrap();
        let result = backend.remove_rule(target).await;
        match (mode, &result) {
            (
                Mode::AccessDenied,
                MutationCallResult::ConfirmedFailure(MutationFailure::PermissionDenied(_)),
            ) => {}
            (Mode::Failed, MutationCallResult::ConfirmedFailure(MutationFailure::Rejected(_))) => {}
            other => panic!("unexpected rule error classification: {other:?}"),
        }
    }
    assert_eq!(fake.device_call_count(), 2);
    assert_eq!(fake.rule_call_count(), 2);
    assert!(
        fake.device_calls
            .lock()
            .unwrap()
            .iter()
            .all(|call| !call.permanent && call.flags == ObservedFlags::mutation())
    );
    assert!(
        fake.rule_calls
            .lock()
            .unwrap()
            .iter()
            .all(|call| call.flags == ObservedFlags::mutation())
    );
}

#[tokio::test]
async fn timeout_before_dispatch_does_not_call_the_service() {
    let bus = TestBus::start();
    let fake = Arc::new(FakeState::default());
    let _server = start_fake(&bus.address, Arc::clone(&fake)).await;
    let backend = connected_backend(&bus.address, Duration::from_millis(60)).await;
    let _held_slot = backend.mutation_slot.lock().await;

    let state = ready_device_state();
    let handle = DeviceHandle::from_state(&state, DeviceId::new(1)).unwrap();
    let mut guard = ActionGuard::new();
    let now = Instant::now();
    let offer = guard
        .request_device_offer(
            &state,
            &handle,
            DeviceAction::Block,
            Persistence::Temporary,
            now,
        )
        .unwrap();
    let intent = guard.confirm_device_offer(&state, offer.id(), now).unwrap();
    let target = intent.verify(&state, now).unwrap();
    let result = backend.apply_temporary_device_policy(target).await;
    assert!(matches!(
        result,
        MutationCallResult::ConfirmedFailure(MutationFailure::NotSent(_))
    ));
    assert_eq!(fake.device_call_count(), 0);

    let rule_state = ready_session_rule_state();
    let rule_handle = RuleHandle::from_state(&rule_state, 0).unwrap();
    let mut rule_guard = ActionGuard::new();
    let rule_offer = rule_guard
        .request_rule_removal_offer(&rule_state, &rule_handle, now)
        .unwrap();
    let rule_intent = rule_guard
        .confirm_rule_removal_offer(&rule_state, rule_offer.id(), now)
        .unwrap();
    let rule_target = rule_intent.verify(&rule_state, now).unwrap();
    let rule_result = backend.remove_rule(rule_target).await;
    assert!(matches!(
        rule_result,
        MutationCallResult::ConfirmedFailure(MutationFailure::NotSent(_))
    ));
    assert_eq!(fake.rule_call_count(), 0);
}

#[tokio::test]
async fn timeout_after_dispatch_is_unknown_and_never_retries() {
    let bus = TestBus::start();
    let fake = Arc::new(FakeState::default());
    let _server = start_fake(&bus.address, Arc::clone(&fake)).await;
    let backend = connected_backend(&bus.address, Duration::from_millis(30)).await;
    fake.set_device_mode(Mode::Delayed(Duration::from_millis(200)));

    let state = ready_device_state();
    let handle = DeviceHandle::from_state(&state, DeviceId::new(1)).unwrap();
    let mut guard = ActionGuard::new();
    let now = Instant::now();
    let offer = guard
        .request_device_offer(
            &state,
            &handle,
            DeviceAction::Allow,
            Persistence::Temporary,
            now,
        )
        .unwrap();
    let intent = guard.confirm_device_offer(&state, offer.id(), now).unwrap();
    let target = intent.verify(&state, now).unwrap();
    let result = backend.apply_temporary_device_policy(target).await;
    assert!(matches!(
        result,
        MutationCallResult::OutcomeUnknown(MutationUncertainty::TimeoutAfterDispatch(_))
    ));
    assert_eq!(fake.device_call_count(), 1);
    assert_eq!(
        fake.device_calls.lock().unwrap()[0].flags,
        ObservedFlags::mutation()
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(fake.device_call_count(), 1);

    fake.set_rule_mode(Mode::Delayed(Duration::from_millis(200)));
    let rule_state = ready_session_rule_state();
    let rule_handle = RuleHandle::from_state(&rule_state, 0).unwrap();
    let mut rule_guard = ActionGuard::new();
    let rule_offer = rule_guard
        .request_rule_removal_offer(&rule_state, &rule_handle, now)
        .unwrap();
    let rule_intent = rule_guard
        .confirm_rule_removal_offer(&rule_state, rule_offer.id(), now)
        .unwrap();
    let rule_target = rule_intent.verify(&rule_state, now).unwrap();
    let rule_result = backend.remove_rule(rule_target).await;
    assert!(matches!(
        rule_result,
        MutationCallResult::OutcomeUnknown(MutationUncertainty::TimeoutAfterDispatch(_))
    ));
    assert_eq!(fake.rule_call_count(), 1);
    assert_eq!(
        fake.rule_calls.lock().unwrap()[0].flags,
        ObservedFlags::mutation()
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(fake.rule_call_count(), 1);
}

#[tokio::test]
async fn connection_loss_during_mutation_is_outcome_unknown_without_retry() {
    let mut bus = TestBus::start();
    let fake = Arc::new(FakeState::default());
    fake.set_device_mode(Mode::Delayed(Duration::from_secs(2)));
    let _server = start_fake(&bus.address, Arc::clone(&fake)).await;
    let backend = connected_backend(&bus.address, Duration::from_secs(2)).await;
    let state = ready_device_state();
    let handle = DeviceHandle::from_state(&state, DeviceId::new(1)).unwrap();
    let mut guard = ActionGuard::new();
    let now = Instant::now();
    let offer = guard
        .request_device_offer(
            &state,
            &handle,
            DeviceAction::Block,
            Persistence::Temporary,
            now,
        )
        .unwrap();
    let intent = guard.confirm_device_offer(&state, offer.id(), now).unwrap();
    let target = intent.verify(&state, now).unwrap();
    let mutation = backend.apply_temporary_device_policy(target);
    let killer = async {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while fake.device_call_count() == 0 {
            assert!(
                tokio::time::Instant::now() < deadline,
                "mutation was not dispatched before the test deadline"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        bus.stop_daemon();
    };
    let (result, ()) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(mutation, killer)
    })
    .await
    .expect("connection-loss test timed out");
    assert!(matches!(
        result,
        MutationCallResult::OutcomeUnknown(
            MutationUncertainty::ConnectionLostAfterDispatch(_)
                | MutationUncertainty::TransportAfterDispatch(_)
        )
    ));
    assert_eq!(fake.device_call_count(), 1);
    assert_eq!(
        fake.device_calls.lock().unwrap()[0].flags,
        ObservedFlags::mutation()
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(fake.device_call_count(), 1);
}

#[tokio::test]
async fn unknown_provenance_rule_never_reaches_the_backend() {
    let bus = TestBus::start();
    let fake = Arc::new(FakeState::default());
    let _server = start_fake(&bus.address, Arc::clone(&fake)).await;
    let _backend = connected_backend(&bus.address, Duration::from_secs(1)).await;
    let state = ready_existing_rule_state();
    let handle = RuleHandle::from_state(&state, 0).unwrap();
    let mut guard = ActionGuard::new();
    let result = guard.request_rule_removal_offer(&state, &handle, Instant::now());
    assert!(matches!(result, Err(GuardError::RuleProvenanceUnknown)));
    assert_eq!(fake.rule_call_count(), 0);
    assert_eq!(fake.device_call_count(), 0);
}

#[tokio::test]
async fn mutation_timeout_is_capped_at_120_seconds() {
    assert_eq!(MUTATION_TIMEOUT, Duration::from_secs(120));
    let bus = TestBus::start();
    let fake = Arc::new(FakeState::default());
    let _server = start_fake(&bus.address, Arc::clone(&fake)).await;
    let backend = connected_backend(&bus.address, Duration::from_secs(500)).await;
    assert_eq!(backend.mutation_timeout, MUTATION_TIMEOUT);
}
