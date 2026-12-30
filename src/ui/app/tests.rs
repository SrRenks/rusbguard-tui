use super::*;
use crate::domain::action_guard::{GuardError, MutationOutcome, OfferId};
use crate::domain::engine::{EngineError, OfferSubject};
use crate::domain::identity::RuleId;
use crate::ui::modal::{HoldFocus, Modal, OfferFocus, OutcomeFocus, PendingQuitFocus};
use crate::ui::session::UsbGuardCli;
use crate::ui::test_support::{
    candidate_state, device_offer, device_offer_for, hold, placement_state, ready_state, report,
    rule_offer, session_rule_state, topology_state, unknown_state,
};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn press(app: &mut App, code: KeyCode) -> UiAction {
    app.handle_key(key(code))
}

#[test]
fn shift_a_and_b_open_manual_permanent_warning_without_mutation_action() {
    let mut app = App::new().with_usbguard_cli(UsbGuardCli::from_version("1.1.4"));
    app.replace_state(ready_state());
    let action = app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::SHIFT));
    assert_eq!(action, UiAction::None);
    assert_eq!(app.modal().map(Modal::kind), Some("permanent_warning"));
    assert!(!app.operation_pending());
    assert!(!app.awaiting_offer());
    match app.modal().expect("warning modal") {
        Modal::PermanentWarning(modal) => {
            assert_eq!(modal.action, DeviceAction::Allow);
            assert_eq!(modal.device_id, crate::domain::identity::DeviceId::new(1));
            assert_eq!(modal.command.as_deref(), Some("usbguard allow-device -p 1"));
        }
        _ => panic!("expected permanent warning"),
    }
    assert_eq!(press(&mut app, KeyCode::Enter), UiAction::None);
    assert!(app.modal().is_none());

    let mut app = App::new().with_usbguard_cli(UsbGuardCli::from_version("1.1.4"));
    app.replace_state(ready_state());
    assert_eq!(press(&mut app, KeyCode::Char('B')), UiAction::None);
    match app.modal().expect("warning modal") {
        Modal::PermanentWarning(modal) => {
            assert_eq!(modal.action, DeviceAction::Block);
            assert_eq!(modal.command.as_deref(), Some("usbguard block-device -p 1"));
        }
        _ => panic!("expected permanent warning"),
    }
}

#[test]
fn new_devices_after_initial_snapshot_pulse_then_expire() {
    let t0 = Instant::now();
    let mut app = App::new();
    app.replace_state_at(ready_state(), t0);
    assert!(!app.has_active_animation());
    app.replace_state_at(topology_state(), t0 + Duration::from_millis(100));
    assert!(app.has_active_animation());
    assert_eq!(
        app.device_animation_frame(crate::domain::identity::DeviceId::new(2)),
        Some(0)
    );
    app.poll_timeouts(t0 + Duration::from_millis(250));
    assert_eq!(
        app.device_animation_frame(crate::domain::identity::DeviceId::new(2)),
        Some(1)
    );
    assert!(app.poll_timeouts(t0 + Duration::from_millis(2000)));
    assert!(!app.has_active_animation());
    assert_eq!(
        app.device_animation_frame(crate::domain::identity::DeviceId::new(2)),
        None
    );
}

#[test]
fn search_live_filters_and_cancel_restores_previous_query() {
    let mut app = App::new();
    app.replace_state(placement_state());
    app.set_search_query("camera".to_owned());
    assert_eq!(app.visible_devices().len(), 1);
    assert_eq!(
        app.visible_devices()[0].id,
        crate::domain::identity::DeviceId::new(2)
    );
    press(&mut app, KeyCode::Char('/'));
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(app.search_query(), "camerax");
    assert!(app.visible_devices().is_empty());
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.search_query(), "camera");
    assert!(app.modal().is_none());
    assert_eq!(app.visible_devices().len(), 1);
    press(&mut app, KeyCode::Esc);
    assert!(!app.search_active());
    assert_eq!(app.visible_devices().len(), 5);
}

#[test]
fn search_navigation_skips_hidden_devices_in_list_view() {
    let mut app = App::new();
    app.replace_state(placement_state());
    press(&mut app, KeyCode::Char('t'));
    app.set_search_query("stick".to_owned());
    assert_eq!(app.visible_devices().len(), 1);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Up);
    assert_eq!(
        app.state()
            .devices()
            .nth(app.selected_device())
            .map(|device| device.id),
        Some(crate::domain::identity::DeviceId::new(3))
    );
}

#[test]
fn permanent_warning_withholds_command_for_unverified_cli_version() {
    let mut app = App::new().with_usbguard_cli(UsbGuardCli::from_version("1.1.3"));
    app.replace_state(ready_state());
    assert_eq!(press(&mut app, KeyCode::Char('A')), UiAction::None);
    match app.modal().expect("warning modal") {
        Modal::PermanentWarning(modal) => {
            assert!(modal.command.is_none());
            assert!(modal.cli.summary().contains("verified only for 1.1.4"));
        }
        _ => panic!("expected permanent warning"),
    }
}

#[test]
fn tab_keys_and_navigation_are_ui_actions() {
    let mut app = App::new();
    assert_eq!(app.device_view(), DeviceView::Tree);
    assert_eq!(press(&mut app, KeyCode::Char('2')), UiAction::None);
    assert_eq!(app.tab(), Tab::Events);
    assert_eq!(press(&mut app, KeyCode::Char('r')), UiAction::Refresh);
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::Quit);
    assert_eq!(
        app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
        UiAction::Quit
    );
    assert_eq!(press(&mut app, KeyCode::Char('5')), UiAction::None);
    assert_eq!(app.tab(), Tab::Events);
    assert_eq!(press(&mut app, KeyCode::Char('1')), UiAction::None);
    assert_eq!(app.tab(), Tab::Devices);
    assert_eq!(press(&mut app, KeyCode::Char('t')), UiAction::None);
    assert_eq!(app.device_view(), DeviceView::List);
    assert_eq!(press(&mut app, KeyCode::Char('t')), UiAction::None);
    assert_eq!(app.device_view(), DeviceView::Tree);
}

#[test]
fn topology_actions_target_the_selected_device_and_placeholders_are_not_actionable() {
    let state = topology_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    assert_eq!(
        app.topology_selected_path(),
        Some("usb1"),
        "first root hub selected"
    );
    assert_eq!(
        press(&mut app, KeyCode::Char('a')),
        UiAction::RequestDeviceOffer {
            device_id: crate::domain::identity::DeviceId::new(1),
            action: DeviceAction::Allow,
        }
    );
    app.apply_offer(Ok(device_offer_for(
        &state,
        crate::domain::identity::DeviceId::new(1),
        DeviceAction::Allow,
    )));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.topology_selected_path(), Some("1-2"));
    assert_eq!(
        press(&mut app, KeyCode::Char('b')),
        UiAction::RequestDeviceOffer {
            device_id: crate::domain::identity::DeviceId::new(2),
            action: DeviceAction::Block,
        }
    );
    app.apply_offer(Ok(device_offer_for(
        &state,
        crate::domain::identity::DeviceId::new(2),
        DeviceAction::Block,
    )));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.topology_selected_path(), Some("1-2.1.2"));
    assert_eq!(
        press(&mut app, KeyCode::Char('a')),
        UiAction::RequestDeviceOffer {
            device_id: crate::domain::identity::DeviceId::new(4),
            action: DeviceAction::Allow,
        }
    );
    app.apply_offer(Ok(device_offer_for(
        &state,
        crate::domain::identity::DeviceId::new(4),
        DeviceAction::Allow,
    )));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(
        app.topology_selected_path(),
        Some(crate::domain::topology::UNPLACED_GROUP_PATH)
    );
    assert_eq!(press(&mut app, KeyCode::Char('b')), UiAction::None);
    assert!(app.notice().unwrap().contains("not a USBGuard device"));
    press(&mut app, KeyCode::Down);
    assert_eq!(
        press(&mut app, KeyCode::Char('b')),
        UiAction::RequestDeviceOffer {
            device_id: crate::domain::identity::DeviceId::new(6),
            action: DeviceAction::Block,
        }
    );
}

#[test]
fn topology_navigation_folds_parents_and_preserves_removed_selection_fallback() {
    let state = topology_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    press(&mut app, KeyCode::Down);
    assert_eq!(app.topology_selected_path(), Some("1-2"));
    press(&mut app, KeyCode::Right);
    assert_eq!(app.topology_selected_path(), Some("1-2.1"));
    press(&mut app, KeyCode::Left);
    assert_eq!(app.topology_selected_path(), Some("1-2.1"));
    press(&mut app, KeyCode::Left);
    assert_eq!(app.topology_selected_path(), Some("1-2"));
    press(&mut app, KeyCode::Char(' '));
    assert!(
        !app.topology_visible()
            .iter()
            .any(|entry| entry.node.path == "1-2.1")
    );
    press(&mut app, KeyCode::Right);
    assert!(
        app.topology_visible()
            .iter()
            .any(|entry| entry.node.path == "1-2.1")
    );
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.topology_selected_path(), Some("1-2.4"));
    app.replace_state(state);
    assert_eq!(app.topology_selected_path(), Some("1-2.4"));
    app.replace_state(ready_state());
    assert_eq!(app.topology_selected_path(), Some("usb1"));
}

#[test]
fn device_view_toggle_preserves_selected_device_across_tree_and_list() {
    let state = topology_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    assert_eq!(app.device_view(), DeviceView::Tree);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.topology_selected_path(), Some("1-2.1"));
    press(&mut app, KeyCode::Char('i'));
    assert!(app.show_inspector());
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.device_view(), DeviceView::List);
    assert_eq!(app.selected_device(), 2);
    assert!(!app.show_inspector());
    assert_eq!(
        press(&mut app, KeyCode::Char('b')),
        UiAction::RequestDeviceOffer {
            device_id: crate::domain::identity::DeviceId::new(3),
            action: DeviceAction::Block,
        }
    );
    app.apply_offer(Ok(device_offer_for(
        &state,
        crate::domain::identity::DeviceId::new(3),
        DeviceAction::Block,
    )));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.selected_device(), 3);
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.device_view(), DeviceView::Tree);
    assert_eq!(app.topology_selected_path(), Some("1-2.1.2"));
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.tab(), Tab::Events);
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.device_view(), DeviceView::Tree);
}

#[test]
fn device_offer_requires_modal_confirmation_and_defaults_to_cancel() {
    let state = ready_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    assert_eq!(
        press(&mut app, KeyCode::Char('a')),
        UiAction::RequestDeviceOffer {
            device_id: crate::domain::identity::DeviceId::new(1),
            action: DeviceAction::Allow,
        }
    );
    assert!(app.awaiting_offer());
    app.apply_offer(Ok(device_offer(&state, DeviceAction::Allow)));
    assert!(!app.awaiting_offer());
    let Some(Modal::Offer(modal)) = app.modal() else {
        panic!("offer modal missing");
    };
    assert_eq!(modal.focus, OfferFocus::Cancel);

    assert_eq!(press(&mut app, KeyCode::Enter), UiAction::None);
    assert!(app.modal().is_none());
    assert!(app.notice().unwrap().contains("Cancelled"));

    assert_eq!(
        press(&mut app, KeyCode::Char('b')),
        UiAction::RequestDeviceOffer {
            device_id: crate::domain::identity::DeviceId::new(1),
            action: DeviceAction::Block,
        }
    );
    app.apply_offer(Ok(device_offer(&state, DeviceAction::Block)));
    press(&mut app, KeyCode::Tab);
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        UiAction::ConfirmOffer {
            offer_id: OfferId::new(11)
        }
    );
    assert!(app.operation_pending());
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::None);
    assert_eq!(app.modal().map(Modal::kind), Some("pending_quit"));
    app.apply_operation(Ok(report(MutationOutcome::ObservedApplied, 5)));
    assert!(matches!(app.modal(), Some(Modal::Outcome(_))));
    press(&mut app, KeyCode::Esc);
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::Quit);
}

#[test]
fn modal_arrow_keys_and_shift_tab_move_focus_without_activating() {
    let state = ready_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    app.apply_offer(Ok(device_offer(&state, DeviceAction::Block)));
    assert!(matches!(
        app.modal(),
        Some(Modal::Offer(modal)) if modal.focus == OfferFocus::Cancel
    ));
    press(&mut app, KeyCode::Right);
    assert!(matches!(
        app.modal(),
        Some(Modal::Offer(modal)) if modal.focus == OfferFocus::Confirm
    ));
    press(&mut app, KeyCode::Down);
    assert!(matches!(
        app.modal(),
        Some(Modal::Offer(modal)) if modal.focus == OfferFocus::Cancel
    ));
    press(&mut app, KeyCode::Left);
    assert!(matches!(
        app.modal(),
        Some(Modal::Offer(modal)) if modal.focus == OfferFocus::Confirm
    ));
    press(&mut app, KeyCode::Up);
    assert!(matches!(
        app.modal(),
        Some(Modal::Offer(modal)) if modal.focus == OfferFocus::Cancel
    ));
    press(&mut app, KeyCode::Right);
    assert_eq!(press(&mut app, KeyCode::Esc), UiAction::None);
    assert!(app.modal().is_none());
    assert!(app.notice().unwrap().contains("Cancelled"));
}

#[test]
fn help_modal_scrolls_and_closes_without_triggering_mutations() {
    let mut app = App::new();
    app.replace_state(ready_state());
    press(&mut app, KeyCode::Char('?'));
    assert!(matches!(app.modal(), Some(Modal::Help(_))));
    press(&mut app, KeyCode::PageDown);
    press(&mut app, KeyCode::Down);
    assert!(matches!(
        app.modal(),
        Some(Modal::Help(modal)) if modal.scroll > 0
    ));
    press(&mut app, KeyCode::PageUp);
    press(&mut app, KeyCode::Esc);
    assert!(app.modal().is_none());
    assert_eq!(
        app.state().status(),
        crate::domain::ConnectionStatus::Connected
    );
}

#[test]
fn hold_modal_arrow_keys_move_between_close_and_acknowledge() {
    let mut app = App::new();
    app.replace_state(ready_state());
    app.apply_hold(Some(hold(true)));
    press(&mut app, KeyCode::Char('h'));
    assert!(matches!(
        app.modal(),
        Some(Modal::Hold(modal)) if modal.focus == HoldFocus::Close
    ));
    press(&mut app, KeyCode::Right);
    assert!(matches!(
        app.modal(),
        Some(Modal::Hold(modal)) if modal.focus == HoldFocus::Acknowledge
    ));
    press(&mut app, KeyCode::Left);
    assert!(matches!(
        app.modal(),
        Some(Modal::Hold(modal)) if modal.focus == HoldFocus::Close
    ));
    press(&mut app, KeyCode::Down);
    assert!(matches!(
        app.modal(),
        Some(Modal::Hold(modal)) if modal.focus == HoldFocus::Acknowledge
    ));
    press(&mut app, KeyCode::Up);
    assert!(matches!(
        app.modal(),
        Some(Modal::Hold(modal)) if modal.focus == HoldFocus::Close
    ));
}

#[test]
fn allow_is_disabled_when_reject_impact_is_candidate_or_unknown() {
    let mut app = App::new();
    app.replace_state(candidate_state());
    assert_eq!(press(&mut app, KeyCode::Char('a')), UiAction::None);
    assert!(app.notice().unwrap().contains("Allow disabled"));
    assert!(app.notice().unwrap().contains("candidate reject rules: 3"));
    assert_eq!(
        press(&mut app, KeyCode::Char('b')),
        UiAction::RequestDeviceOffer {
            device_id: crate::domain::identity::DeviceId::new(1),
            action: DeviceAction::Block,
        }
    );

    let mut app = App::new();
    app.replace_state(unknown_state());
    assert_eq!(press(&mut app, KeyCode::Char('a')), UiAction::None);
    assert!(app.notice().unwrap().contains("reject impact unknown"));
    assert!(app.notice().unwrap().contains("selector probe failed"));
}

#[test]
fn stale_state_and_hold_block_actions_and_quit() {
    let mut app = App::new();
    app.replace_state(ready_state());
    app.state_mut().set_connecting();
    assert_eq!(press(&mut app, KeyCode::Char('b')), UiAction::None);
    assert!(app.notice().unwrap().contains("disabled"));

    let mut app = App::new();
    app.replace_state(ready_state());
    app.apply_hold(Some(hold(false)));
    assert_eq!(press(&mut app, KeyCode::Char('b')), UiAction::None);
    assert!(app.notice().unwrap().contains("outcome unknown"));
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::None);
    assert_eq!(app.modal().map(Modal::kind), Some("pending_quit"));
    press(&mut app, KeyCode::Esc);
    app.apply_hold(Some(hold(true)));
    assert_eq!(press(&mut app, KeyCode::Char('b')), UiAction::None);
    assert!(app.notice().unwrap().contains("acknowledge"));
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::None);
    assert_eq!(app.modal().map(Modal::kind), Some("pending_quit"));
    press(&mut app, KeyCode::Esc);
    app.apply_hold(None);
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::Quit);
}

#[test]
fn existing_rule_removal_is_disabled_but_session_rule_requires_exact_id() {
    let mut app = App::new();
    app.replace_state(ready_state());
    press(&mut app, KeyCode::Char('3'));
    assert_eq!(press(&mut app, KeyCode::Char('x')), UiAction::None);
    assert!(app.notice().unwrap().contains("provenance is unknown"));

    let state = session_rule_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    press(&mut app, KeyCode::Char('3'));
    assert_eq!(
        press(&mut app, KeyCode::Char('x')),
        UiAction::RequestRuleRemovalOffer {
            rule_id: RuleId::new(9)
        }
    );
    app.apply_offer(Ok(rule_offer(&state)));
    press(&mut app, KeyCode::Tab);
    assert!(matches!(
        app.modal(),
        Some(Modal::Offer(modal)) if modal.focus == OfferFocus::RuleId
    ));
    press(&mut app, KeyCode::Char('8'));
    press(&mut app, KeyCode::Tab);
    assert_eq!(press(&mut app, KeyCode::Enter), UiAction::None);
    assert!(app.notice().unwrap().contains("Confirm disabled"));
    assert!(app.modal().is_some());

    let state = session_rule_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    press(&mut app, KeyCode::Char('3'));
    press(&mut app, KeyCode::Char('x'));
    app.apply_offer(Ok(rule_offer(&state)));
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('9'));
    press(&mut app, KeyCode::Enter);
    assert!(matches!(
        app.modal(),
        Some(Modal::Offer(modal)) if modal.focus == OfferFocus::Confirm
    ));
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        UiAction::ConfirmOffer {
            offer_id: OfferId::new(12)
        }
    );
}

#[test]
fn offer_expiry_and_state_changes_invalidate_modal() {
    let state = ready_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    app.apply_offer(Ok(device_offer(&state, DeviceAction::Block)));
    assert!(!app.poll_timeouts(Instant::now()));
    assert!(app.poll_timeouts(Instant::now() + std::time::Duration::from_secs(61)));
    assert!(app.modal().is_none());
    assert!(app.notice().unwrap().contains("expired"));

    let mut app = App::new();
    app.replace_state(state.clone());
    app.apply_offer(Ok(device_offer(&state, DeviceAction::Block)));
    let mut changed = state.clone();
    changed.record_event(crate::domain::BackendEvent::ExceptionMessage {
        context: "test".to_owned(),
        object: "state".to_owned(),
        reason: "changed".to_owned(),
    });
    app.replace_state(changed);
    assert!(app.modal().is_none());
    assert!(app.notice().unwrap().contains("invalidated"));
}

#[test]
fn periodic_redraw_is_only_requested_for_clock_bearing_views() {
    let state = ready_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    assert!(!app.needs_periodic_redraw());
    app.set_tab(Tab::Diagnostics);
    assert!(app.needs_periodic_redraw());
    app.set_tab(Tab::Devices);
    assert!(!app.needs_periodic_redraw());

    app.apply_offer(Ok(device_offer(&state, DeviceAction::Block)));
    assert!(app.needs_periodic_redraw());
    press(&mut app, KeyCode::Esc);
    assert!(!app.needs_periodic_redraw());

    app.apply_hold(Some(hold(true)));
    app.apply_operation(Ok(report(MutationOutcome::ObservedApplied, 12)));
    assert!(app.needs_periodic_redraw());
    app.apply_hold(None);
    assert!(!app.needs_periodic_redraw());

    app.apply_hold(Some(hold(true)));
    press(&mut app, KeyCode::Char('h'));
    assert!(app.needs_periodic_redraw());
    press(&mut app, KeyCode::Esc);
    assert!(!app.needs_periodic_redraw());
}

#[test]
fn hold_review_requires_reconciliation_before_acknowledgement() {
    let mut app = App::new();
    app.replace_state(ready_state());
    app.apply_hold(Some(hold(false)));
    assert_eq!(press(&mut app, KeyCode::Char('h')), UiAction::None);
    assert!(matches!(
        app.modal(),
        Some(Modal::Hold(modal)) if modal.focus == HoldFocus::Close
    ));
    press(&mut app, KeyCode::Tab);
    assert!(matches!(
        app.modal(),
        Some(Modal::Hold(modal)) if modal.focus == HoldFocus::Close
    ));
    press(&mut app, KeyCode::Esc);
    assert!(app.modal().is_none());

    app.apply_hold(Some(hold(true)));
    press(&mut app, KeyCode::Char('h'));
    press(&mut app, KeyCode::Tab);
    assert_eq!(press(&mut app, KeyCode::Enter), UiAction::AcknowledgeHold);
    app.apply_hold_ack(Ok(()));
    app.apply_hold(None);
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::Quit);
}

#[test]
fn outcome_modal_acknowledgement_is_disabled_until_reconciled() {
    let mut app = App::new();
    app.replace_state(ready_state());
    app.apply_hold(Some(hold(false)));
    app.apply_operation(Ok(report(MutationOutcome::OutcomeUnknown, 12)));
    assert!(matches!(app.modal(), Some(Modal::Outcome(_))));
    press(&mut app, KeyCode::Tab);
    assert!(matches!(
        app.modal(),
        Some(Modal::Outcome(modal)) if modal.focus == OutcomeFocus::Close
    ));

    let mut app = App::new();
    app.replace_state(ready_state());
    app.apply_hold(Some(hold(true)));
    app.apply_operation(Ok(report(MutationOutcome::OutcomeUnknown, 12)));
    press(&mut app, KeyCode::Tab);
    assert!(matches!(
        app.modal(),
        Some(Modal::Outcome(modal)) if modal.focus == OutcomeFocus::Acknowledge
    ));
    assert_eq!(press(&mut app, KeyCode::Enter), UiAction::AcknowledgeHold);
}

#[test]
fn reveal_is_explicit_and_resets_on_tab_change() {
    let mut app = App::new();
    app.replace_state(ready_state());
    assert!(!app.reveal_sensitive());
    press(&mut app, KeyCode::Char('v'));
    assert!(app.reveal_sensitive());
    assert!(app.notice().unwrap().contains("revealed"));
    press(&mut app, KeyCode::Char('2'));
    assert!(!app.reveal_sensitive());
    assert_eq!(app.tab(), Tab::Events);
}

#[test]
fn inspector_toggle_and_scroll_are_keyboard_reachable() {
    let mut app = App::new();
    app.replace_state(ready_state());
    press(&mut app, KeyCode::Char('i'));
    assert!(app.show_inspector());
    press(&mut app, KeyCode::PageDown);
    assert_eq!(app.inspector_scroll(), 5);
    press(&mut app, KeyCode::Esc);
    assert!(!app.show_inspector());
    assert_eq!(app.inspector_scroll(), 0);
}

#[test]
fn offer_errors_and_command_failures_are_surfaced() {
    let mut app = App::new();
    app.replace_state(ready_state());
    press(&mut app, KeyCode::Char('a'));
    app.apply_offer(Err(EngineError::Guard(GuardError::StateNotReady)));
    assert!(!app.awaiting_offer());
    assert!(app.notice().unwrap().contains("Action unavailable"));
    app.apply_offer(Ok(device_offer(&ready_state(), DeviceAction::Block)));
    assert!(matches!(app.modal(), Some(Modal::Offer(_))));
    app.command_failed("Confirmation was not sent");
    assert!(app.notice().unwrap().contains("not sent"));
}

#[test]
fn worker_stop_preserves_specific_worker_error() {
    let mut app = App::new();
    app.state_mut().set_disconnected("specific worker error");
    app.worker_stopped();
    assert_eq!(app.state().last_error(), Some("specific worker error"));

    let mut app = App::new();
    app.replace_state(ready_state());
    app.worker_stopped();
    assert_eq!(app.state().last_error(), Some("backend worker stopped"));
}

#[test]
fn modal_exposes_privacy_reveal_and_help_closes() {
    let state = ready_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    app.apply_offer(Ok(device_offer(&state, DeviceAction::Block)));
    press(&mut app, KeyCode::Char('v'));
    assert!(app.reveal_sensitive());
    assert!(matches!(app.modal(), Some(Modal::Offer(_))));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('?'));
    assert!(matches!(app.modal(), Some(Modal::Help(_))));
    press(&mut app, KeyCode::Esc);
    assert!(app.modal().is_none());
}

#[test]
fn rule_offer_carries_only_session_rule_subject_and_opaque_id() {
    let state = session_rule_state();
    let view = rule_offer(&state);
    match view.subject {
        OfferSubject::RuleRemoval { rule_id, .. } => assert_eq!(rule_id, RuleId::new(9)),
        _ => panic!("expected rule removal offer"),
    }
    assert_eq!(
        view.offer.kind(),
        crate::domain::action_guard::OfferKind::RuleRemoval
    );
}

#[test]
fn operation_hold_gap_blocks_quit_and_actions_until_hold_event() {
    let mut app = App::new();
    app.replace_state(ready_state());
    app.apply_operation(Ok(report(MutationOutcome::OutcomeUnknown, 12)));
    assert_eq!(press(&mut app, KeyCode::Esc), UiAction::None);
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::None);
    assert_eq!(app.modal().map(Modal::kind), Some("pending_quit"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(press(&mut app, KeyCode::Char('b')), UiAction::None);
    assert!(app.notice().unwrap().contains("hold state"));
    app.apply_hold(Some(hold(false)));
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::None);
    assert_eq!(app.modal().map(Modal::kind), Some("pending_quit"));
    press(&mut app, KeyCode::Esc);
    app.apply_hold(None);
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::Quit);
}

#[test]
fn hold_survives_reconnect_and_navigation_until_acknowledged() {
    let mut app = App::new();
    app.replace_state(ready_state());
    app.apply_operation(Ok(report(MutationOutcome::OutcomeUnknown, 12)));
    assert_eq!(press(&mut app, KeyCode::Esc), UiAction::None);
    app.apply_hold(Some(hold(false)));
    for tab in [
        KeyCode::Char('1'),
        KeyCode::Char('2'),
        KeyCode::Char('3'),
        KeyCode::Char('4'),
    ] {
        assert_eq!(press(&mut app, tab), UiAction::None);
    }
    app.replace_state(ready_state());
    press(&mut app, KeyCode::Char('1'));
    assert_eq!(press(&mut app, KeyCode::Char('b')), UiAction::None);
    assert!(app.notice().unwrap().contains("mutation outcome unknown"));
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::None);
    assert_eq!(app.modal().map(Modal::kind), Some("pending_quit"));
    press(&mut app, KeyCode::Esc);
    app.apply_hold(Some(hold(true)));
    assert_eq!(press(&mut app, KeyCode::Char('b')), UiAction::None);
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::None);
    assert_eq!(app.modal().map(Modal::kind), Some("pending_quit"));
    press(&mut app, KeyCode::Esc);
    app.apply_hold_ack(Ok(()));
    app.apply_hold(None);
    assert!(matches!(
        press(&mut app, KeyCode::Char('b')),
        UiAction::RequestDeviceOffer { .. }
    ));
}

#[test]
fn pending_operation_quit_modal_defaults_wait_and_allows_quit_anyway() {
    let state = ready_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    assert!(matches!(
        press(&mut app, KeyCode::Char('a')),
        UiAction::RequestDeviceOffer { .. }
    ));
    app.apply_offer(Ok(device_offer(&state, DeviceAction::Allow)));
    press(&mut app, KeyCode::Tab);
    assert!(matches!(
        press(&mut app, KeyCode::Enter),
        UiAction::ConfirmOffer { .. }
    ));
    assert!(app.operation_pending());
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::None);
    assert!(matches!(
        app.modal(),
        Some(Modal::PendingQuit(modal))
            if modal.focus == PendingQuitFocus::Wait
                && modal.reason == crate::ui::modal::PendingQuitReason::Operation
    ));
    assert_eq!(press(&mut app, KeyCode::Enter), UiAction::None);
    assert!(app.modal().is_none());
    assert!(app.operation_pending());
    let action = app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert_eq!(action, UiAction::None);
    assert_eq!(app.modal().map(Modal::kind), Some("pending_quit"));
    press(&mut app, KeyCode::Tab);
    assert!(matches!(
        app.modal(),
        Some(Modal::PendingQuit(modal)) if modal.focus == PendingQuitFocus::QuitAnyway
    ));
    assert_eq!(press(&mut app, KeyCode::Enter), UiAction::Quit);
}

#[test]
fn hold_quit_modal_allows_explicit_quit_anyway() {
    let mut app = App::new();
    app.replace_state(ready_state());
    app.apply_hold(Some(hold(false)));
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::None);
    assert!(matches!(
        app.modal(),
        Some(Modal::PendingQuit(modal))
            if modal.reason == crate::ui::modal::PendingQuitReason::HoldActive
    ));
    press(&mut app, KeyCode::Tab);
    assert_eq!(press(&mut app, KeyCode::Enter), UiAction::Quit);
}

#[test]
fn offer_modal_q_and_ctrl_c_cancel_without_mutation() {
    let state = ready_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    app.apply_offer(Ok(device_offer(&state, DeviceAction::Allow)));
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::None);
    assert!(app.modal().is_none());
    assert!(app.notice().unwrap().contains("Cancelled"));
    assert!(!app.operation_pending());

    app.apply_offer(Ok(device_offer(&state, DeviceAction::Allow)));
    let action = app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert_eq!(action, UiAction::None);
    assert!(app.modal().is_none());
    assert!(app.notice().unwrap().contains("Cancelled"));
}

#[test]
fn awaiting_offer_q_cancels_and_ignores_late_offer() {
    let state = ready_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    assert!(matches!(
        press(&mut app, KeyCode::Char('a')),
        UiAction::RequestDeviceOffer { .. }
    ));
    assert!(app.awaiting_offer());
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::None);
    assert!(!app.awaiting_offer());
    assert!(app.notice().unwrap().contains("cancelled"));
    app.apply_offer(Ok(device_offer(&state, DeviceAction::Allow)));
    assert!(app.modal().is_none());
    assert_eq!(press(&mut app, KeyCode::Char('q')), UiAction::Quit);
}
