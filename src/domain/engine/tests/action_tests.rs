use super::*;

#[tokio::test]
async fn offer_refreshes_state_and_allow_is_gated_by_fresh_reject_analysis() {
    let backend = FakeBackend::new();
    backend.set_rules(vec![RawRule {
        id: RuleId::new(2),
        text: "reject name \"Keyboard\"".to_owned(),
    }]);
    backend.set_selector_response(
        "name \"Keyboard\"",
        vec![RawDevice {
            id: DeviceId::new(1),
            rule: "allow id 1:2 name \"Keyboard\"".to_owned(),
            metadata: None,
        }],
    );
    let engine = ready_engine(&backend).await;
    let allow = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Allow)
        .await;
    assert!(matches!(
        allow,
        Err(EngineError::Guard(GuardError::AllowNotPermitted))
    ));
    let block = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    match block.subject {
        OfferSubject::Device {
            device_id,
            current_target,
            reject_impact,
            ..
        } => {
            assert_eq!(device_id, DeviceId::new(1));
            assert_eq!(current_target, crate::domain::AuthorizationTarget::Allow);
            assert!(matches!(
                reject_impact,
                crate::domain::reject::RejectImpact::Candidate { .. }
            ));
        }
        _ => panic!("expected device offer"),
    }
    assert!(
        backend
            .match_queries()
            .contains(&"name \"Keyboard\"".to_owned())
    );
}

#[tokio::test]
async fn device_success_reconciles_to_observed_applied_once() {
    let backend = FakeBackend::new();
    backend.set_apply_device_on_call(true);
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    let report = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_eq!(report.outcome, MutationOutcome::ObservedApplied);
    assert!(report.failure.is_none());
    assert!(report.ambiguity.is_none());
    assert!(!report.hold_active);
    assert_eq!(
        backend.device_mutations(),
        vec![DeviceMutation {
            device_id: DeviceId::new(1),
            action: DeviceAction::Block,
            persistence: Persistence::Temporary,
        }]
    );
    assert_eq!(
        engine
            .state()
            .device(DeviceId::new(1))
            .and_then(|device| device.target),
        Some(crate::domain::AuthorizationTarget::Block)
    );
}

#[tokio::test]
async fn device_preflight_change_aborts_without_a_backend_call() {
    let backend = FakeBackend::new();
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    backend.set_device_target(1, "block");
    let report = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_not_applied(&report);
    assert!(backend.device_mutations().is_empty());

    let backend = FakeBackend::new();
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Allow)
        .await
        .unwrap();
    backend.set_rules(vec![RawRule {
        id: RuleId::new(9),
        text: "reject name \"Keyboard\"".to_owned(),
    }]);
    backend.set_selector_response(
        "name \"Keyboard\"",
        vec![RawDevice {
            id: DeviceId::new(1),
            rule: "allow id 1:2 name \"Keyboard\"".to_owned(),
            metadata: None,
        }],
    );
    let report = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_not_applied(&report);
    assert!(backend.device_mutations().is_empty());
}

#[tokio::test]
async fn device_removal_or_fingerprint_change_before_confirm_aborts() {
    let backend = FakeBackend::new();
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    backend.devices.lock().unwrap().clear();
    let report = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_not_applied(&report);
    assert!(backend.device_mutations().is_empty());

    let backend = FakeBackend::new();
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    backend.devices.lock().unwrap()[0].rule =
        "allow id 1:2 serial \"SERIAL-REPLACED\" name \"Keyboard\"".to_owned();
    let report = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_not_applied(&report);
    assert!(backend.device_mutations().is_empty());
}

#[tokio::test]
async fn device_explicit_failure_is_confirmed_not_applied() {
    let backend = FakeBackend::new();
    backend.set_mutation_result(MutationCallResult::ConfirmedFailure(
        MutationFailure::PermissionDenied("Not authorized.".to_owned()),
    ));
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    let report = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_not_applied(&report);
    assert!(matches!(
        report.failure,
        Some(MutationFailure::PermissionDenied(_))
    ));
    assert_eq!(backend.device_mutations().len(), 1);
}

#[tokio::test]
async fn outcome_unknown_enters_hold_and_requires_reconciliation_and_acknowledgement() {
    let backend = FakeBackend::new();
    backend.set_mutation_result(MutationCallResult::OutcomeUnknown(
        MutationUncertainty::TimeoutAfterDispatch("timed out".to_owned()),
    ));
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    let report = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_eq!(report.outcome, MutationOutcome::OutcomeUnknown);
    assert!(report.hold_active);
    assert!(report.hold_reconciled);
    assert!(report.ambiguity.is_some());
    assert_eq!(backend.device_mutations().len(), 1);

    assert!(matches!(
        engine
            .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Allow)
            .await,
        Err(EngineError::Guard(GuardError::MutationHoldActive))
    ));
    engine.acknowledge_hold().unwrap();
    assert!(engine.hold().is_none());
    let next = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Allow)
        .await;
    assert!(next.is_ok());
    assert_eq!(backend.device_mutations().len(), 1);
}

#[tokio::test]
async fn connection_loss_unknown_stays_on_hold_until_a_later_reconciliation() {
    let backend = FakeBackend::new();
    backend.set_mutation_result(MutationCallResult::OutcomeUnknown(
        MutationUncertainty::ConnectionLostAfterDispatch("lost".to_owned()),
    ));
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    backend.set_fail_devices_after_call(true);
    let report = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_eq!(report.outcome, MutationOutcome::OutcomeUnknown);
    assert!(report.hold_active);
    assert!(!report.hold_reconciled);
    assert!(matches!(
        engine
            .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
            .await,
        Err(EngineError::Guard(GuardError::MutationHoldActive))
    ));
    *backend.devices_error.lock().unwrap() = None;
    engine.refresh(&backend).await;
    assert!(engine.hold().unwrap().is_reconciled());
    assert!(matches!(
        engine
            .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
            .await,
        Err(EngineError::Guard(GuardError::MutationHoldActive))
    ));
    engine.acknowledge_hold().unwrap();
    assert!(
        engine
            .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn engine_state_invalidation_cancels_pending_offer() {
    let backend = FakeBackend::new();
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    engine.record_event(BackendEvent::ServiceOwnerChanged {
        has_owner: false,
        owner: None,
    });
    assert!(matches!(
        engine.confirm_offer(&backend, offer.offer.id()).await,
        Err(EngineError::OfferNotFound)
    ));
    assert!(backend.device_mutations().is_empty());
}

#[tokio::test]
async fn unknown_provenance_rule_is_refused_without_query_or_mutation() {
    let backend = FakeBackend::new();
    backend.set_rules(vec![RawRule {
        id: RuleId::new(5),
        text: "allow id 1:2 name \"Keyboard\"".to_owned(),
    }]);
    let engine = ready_engine(&backend).await;
    let result = engine
        .request_rule_removal_offer(&backend, RuleId::new(5))
        .await;
    assert!(matches!(
        result,
        Err(EngineError::Guard(GuardError::RuleProvenanceUnknown))
    ));
    assert!(backend.match_queries().is_empty());
    assert!(backend.rule_mutations().is_empty());
}

#[tokio::test]
async fn session_rule_removal_previews_candidates_and_reconciles_removal() {
    let backend = FakeBackend::new();
    let rule_text = "allow id 1:2 name \"Session\"";
    backend.set_rules(vec![RawRule {
        id: RuleId::new(7),
        text: rule_text.to_owned(),
    }]);
    backend.set_selector_response(
        "id 1:2 name \"Session\"",
        vec![RawDevice {
            id: DeviceId::new(1),
            rule: "allow id 1:2 name \"Session\"".to_owned(),
            metadata: None,
        }],
    );
    backend.set_remove_rule_on_call(true);
    let engine = connected_engine();
    session_rule_state(&engine, 7, rule_text);
    engine.refresh(&backend).await;
    assert!(engine.state().rules()[0].is_session_added());
    let offer = engine
        .request_rule_removal_offer(&backend, RuleId::new(7))
        .await
        .unwrap();
    match &offer.subject {
        OfferSubject::RuleRemoval {
            rule_id,
            candidate_devices,
            ..
        } => {
            assert_eq!(*rule_id, RuleId::new(7));
            assert_eq!(
                candidate_devices,
                &vec![crate::domain::engine::CandidateDevice {
                    device_id: DeviceId::new(1),
                    current_target: Some(crate::domain::AuthorizationTarget::Allow),
                }]
            );
        }
        _ => panic!("expected rule offer"),
    }
    let report = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_eq!(report.outcome, MutationOutcome::RemovedObserved);
    assert!(report.failure.is_none());
    assert_eq!(
        backend.rule_mutations(),
        vec![RuleMutation {
            rule_id: RuleId::new(7),
            provenance_session: true,
        }]
    );
}

#[tokio::test]
async fn rule_preview_failure_and_candidate_change_abort_before_mutation() {
    let backend = FakeBackend::new();
    let rule_text = "allow id 1:2 name \"Session\"";
    backend.set_rules(vec![RawRule {
        id: RuleId::new(7),
        text: rule_text.to_owned(),
    }]);
    let selector = "id 1:2 name \"Session\"";
    backend.set_selector_error(
        selector,
        BackendError::PermissionDenied("selector denied".to_owned()),
    );
    let engine = connected_engine();
    session_rule_state(&engine, 7, rule_text);
    engine.refresh(&backend).await;
    assert!(matches!(
        engine
            .request_rule_removal_offer(&backend, RuleId::new(7))
            .await,
        Err(EngineError::RulePreviewUnavailable(_))
    ));
    assert!(backend.rule_mutations().is_empty());

    backend.selector_errors.lock().unwrap().remove(selector);
    backend.set_selector_response(selector, Vec::new());
    let offer = engine
        .request_rule_removal_offer(&backend, RuleId::new(7))
        .await
        .unwrap();
    backend.set_selector_response(
        selector,
        vec![RawDevice {
            id: DeviceId::new(1),
            rule: "allow id 1:2 name \"Session\"".to_owned(),
            metadata: None,
        }],
    );
    let report = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_not_applied(&report);
    assert!(backend.rule_mutations().is_empty());
}

#[tokio::test]
async fn rule_removal_reconciles_reused_id_with_different_text_as_conflict() {
    let backend = FakeBackend::new();
    let rule_text = "allow id 1:2 name \"Session\"";
    backend.set_rules(vec![RawRule {
        id: RuleId::new(7),
        text: rule_text.to_owned(),
    }]);
    backend.set_replace_removed_rule_text(Some("block id 1:2 name \"Session\""));
    let engine = connected_engine();
    session_rule_state(&engine, 7, rule_text);
    engine.refresh(&backend).await;
    let offer = engine
        .request_rule_removal_offer(&backend, RuleId::new(7))
        .await
        .unwrap();
    let report = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_eq!(report.outcome, MutationOutcome::Conflict);
    assert!(!report.hold_active);
}

#[tokio::test]
async fn device_offer_absent_or_reject_action_is_refused() {
    let backend = FakeBackend::new();
    let engine = ready_engine(&backend).await;
    assert!(matches!(
        engine
            .request_device_offer(&backend, DeviceId::new(99), DeviceAction::Block)
            .await,
        Err(EngineError::Guard(GuardError::DeviceChanged))
    ));
    assert!(matches!(
        engine
            .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Reject)
            .await,
        Err(EngineError::Guard(GuardError::UnsupportedAction))
    ));
    assert!(backend.device_mutations().is_empty());
}

#[tokio::test]
async fn confirm_unknown_offer_id_is_refused() {
    let backend = FakeBackend::new();
    let engine = ready_engine(&backend).await;
    assert!(matches!(
        engine.confirm_offer(&backend, OfferId::new(999)).await,
        Err(EngineError::OfferNotFound)
    ));
    assert!(backend.device_mutations().is_empty());
}

#[tokio::test]
async fn offer_expires_at_sixty_seconds_without_dispatch() {
    let backend = FakeBackend::new();
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    let expired = std::time::Instant::now() + std::time::Duration::from_secs(61);
    let result = engine
        .confirm_offer_with_now(&backend, offer.offer.id(), expired)
        .await;
    assert!(matches!(
        result,
        Err(EngineError::Guard(GuardError::OfferExpired))
    ));
    assert!(backend.device_mutations().is_empty());
}

#[tokio::test]
async fn generation_and_refresh_invalidation_cancel_pending_offers() {
    let backend = FakeBackend::new();
    let engine = ready_engine(&backend).await;
    let generation_offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    engine.set_connected(ConnectionGeneration::new(2));
    assert!(matches!(
        engine
            .confirm_offer(&backend, generation_offer.offer.id())
            .await,
        Err(EngineError::OfferNotFound)
    ));
    assert!(backend.device_mutations().is_empty());

    let refresh_offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    engine.refresh(&backend).await;
    assert!(matches!(
        engine
            .confirm_offer(&backend, refresh_offer.offer.id())
            .await,
        Err(EngineError::OfferNotFound)
    ));
    assert!(backend.device_mutations().is_empty());
}

#[tokio::test]
async fn preflight_read_failure_is_not_applied_without_dispatch() {
    let backend = FakeBackend::new();
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    *backend.devices_error.lock().unwrap() =
        Some(BackendError::Unavailable("device read failed".to_owned()));
    let report = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_not_applied(&report);
    assert!(matches!(report.failure, Some(MutationFailure::NotSent(_))));
    assert!(backend.device_mutations().is_empty());
    assert!(!engine.state().is_mutation_ready());
}

#[tokio::test]
async fn incomplete_reject_analysis_refuses_allow_and_recovers_after_probe() {
    let backend = FakeBackend::new();
    backend.set_rules(vec![RawRule {
        id: RuleId::new(8),
        text: "reject name \"Keyboard\"".to_owned(),
    }]);
    backend.set_selector_error(
        "name \"Keyboard\"",
        BackendError::Unavailable("selector probe failed".to_owned()),
    );
    let engine = ready_engine(&backend).await;
    assert!(matches!(
        engine
            .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Allow)
            .await,
        Err(EngineError::Guard(GuardError::AllowNotPermitted))
    ));
    let block = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    match block.subject {
        OfferSubject::Device { reject_impact, .. } => {
            assert!(matches!(
                reject_impact,
                crate::domain::reject::RejectImpact::Unknown { .. }
            ));
        }
        _ => panic!("expected device offer"),
    }
    assert!(backend.device_mutations().is_empty());

    backend.selector_errors.lock().unwrap().clear();
    engine.refresh(&backend).await;
    assert!(
        engine
            .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Allow)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn second_confirmation_is_refused_without_duplicate_mutation() {
    let backend = FakeBackend::new();
    backend.set_apply_device_on_call(true);
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    let first = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_eq!(first.outcome, MutationOutcome::ObservedApplied);
    let second = engine.confirm_offer(&backend, offer.offer.id()).await;
    assert!(matches!(second, Err(EngineError::OfferNotFound)));
    assert_eq!(backend.device_mutations().len(), 1);
}

#[tokio::test]
async fn accepted_reply_without_observation_is_conflict_or_unverified() {
    let backend = FakeBackend::new();
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    let report = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_eq!(report.outcome, MutationOutcome::Conflict);
    assert!(report.failure.is_none());
    assert!(report.ambiguity.is_none());
    assert!(!report.hold_active);
    assert_eq!(backend.device_mutations().len(), 1);

    let backend = FakeBackend::new();
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    backend.set_fail_devices_after_call(true);
    let report = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_eq!(report.outcome, MutationOutcome::Accepted);
    assert!(report.failure.is_none());
    assert!(report.ambiguity.is_none());
    assert!(!report.hold_active);
    assert!(!engine.state().is_mutation_ready());
    assert_eq!(backend.device_mutations().len(), 1);
}

#[tokio::test]
async fn confirmation_expires_when_preflight_uses_the_remaining_lifetime() {
    let backend = FakeBackend::new();
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    let expires_at = offer.offer.expires_at();
    let confirm_now = expires_at - std::time::Duration::from_millis(40);
    backend.set_read_delay(Some(std::time::Duration::from_millis(120)));
    let result = engine
        .confirm_offer_with_now(&backend, offer.offer.id(), confirm_now)
        .await;
    assert!(matches!(
        result,
        Err(EngineError::Guard(GuardError::OfferExpired))
    ));
    assert!(backend.device_mutations().is_empty());
}

#[tokio::test]
async fn not_sent_failure_does_not_enter_hold_or_retry() {
    let backend = FakeBackend::new();
    backend.set_mutation_result(MutationCallResult::ConfirmedFailure(
        MutationFailure::NotSent("connection closed before dispatch".to_owned()),
    ));
    let engine = ready_engine(&backend).await;
    let offer = engine
        .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
        .await
        .unwrap();
    let report = engine
        .confirm_offer(&backend, offer.offer.id())
        .await
        .unwrap();
    assert_not_applied(&report);
    assert!(matches!(report.failure, Some(MutationFailure::NotSent(_))));
    assert!(!report.hold_active);
    assert!(engine.hold().is_none());
    assert_eq!(backend.device_mutations().len(), 1);
    assert!(
        engine
            .request_device_offer(&backend, DeviceId::new(1), DeviceAction::Block)
            .await
            .is_ok()
    );
    assert_eq!(backend.device_mutations().len(), 1);
}
