use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

use crate::domain::action_guard::{DeviceAction, MutationOutcome};
use crate::domain::backend::{BackendEvent, RawRule};
use crate::domain::backend::{MutationFailure, MutationUncertainty};
use crate::domain::engine::EngineError;
use crate::domain::identity::DeviceId;
use crate::ui::app::App;
use crate::ui::render;
use crate::ui::session::UsbGuardCli;
use crate::ui::test_support::{
    candidate_state, device_offer, hold, placement_state, ready_state, report, rule_offer,
    session_rule_state, topology_state,
};

fn press(app: &mut App, code: KeyCode) {
    app.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn render_text(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| render(frame, app)).unwrap();
    let buffer = terminal.backend().buffer();
    let mut output = String::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            output.push_str(buffer.cell((x, y)).map(|cell| cell.symbol()).unwrap_or(" "));
        }
        output.push('\n');
    }
    output
}

fn assert_no_secrets(text: &str) {
    for secret in [
        "DEVICE-SERIAL-SECRET",
        "OTHER-SERIAL-SECRET",
        "PARENT-SECRET",
        "RULE-SERIAL-SECRET",
        "RULE-HASH-SECRET",
        "SESSION-RULE-SECRET",
        "0123456789abcdef0123456789abcdef",
        "11111111111111111111111111111111",
    ] {
        assert!(!text.contains(secret), "secret leaked: {secret}\n{text}");
    }
}

#[test]
fn permanent_warning_shows_risk_exact_command_and_only_back() {
    let mut app = App::new().with_usbguard_cli(UsbGuardCli::from_version("1.1.4"));
    app.replace_state(ready_state());
    press(&mut app, KeyCode::Char('A'));
    let text = render_text(&app, 110, 34);
    assert!(text.contains("WARNING: PERMANENT POLICY CHANGE AT YOUR OWN RISK"));
    assert!(text.contains("permanent allow"));
    assert!(text.contains("usbguard allow-device -p 1"));
    assert!(text.contains("Back"));
    assert!(!text.contains("Confirm"));
    assert!(!text.contains("Cancel"));
    assert_no_secrets(&text);
}

#[test]
fn permanent_warning_withholds_command_when_cli_version_does_not_match() {
    let mut app = App::new().with_usbguard_cli(UsbGuardCli::from_version("1.1.3"));
    app.replace_state(ready_state());
    press(&mut app, KeyCode::Char('B'));
    let text = render_text(&app, 110, 34);
    assert!(text.contains("Exact command withheld"));
    assert!(text.contains("1.1.3"));
    assert!(text.contains("verified only for 1.1.4"));
    assert!(!text.contains("usbguard block-device -p 1"));
    assert!(text.contains("Back"));
    assert!(!text.contains("Confirm"));
}

#[test]
fn new_device_animation_uses_style_only_and_expires() {
    let t0 = Instant::now();
    let mut app = App::new();
    app.replace_state_at(ready_state(), t0);
    app.replace_state_at(topology_state(), t0 + Duration::from_millis(100));
    app.poll_timeouts(t0 + Duration::from_millis(252));
    let animated = render_text(&app, 140, 40);
    assert!(app.has_active_animation());
    assert!(!animated.contains("* "), "{animated}");
    app.poll_timeouts(t0 + Duration::from_millis(2000));
    let settled = render_text(&app, 140, 40);
    assert!(!app.has_active_animation());
    assert!(!settled.contains("* "), "{settled}");
}

#[test]
fn devices_table_and_details_show_placement_evidence() {
    let mut app = App::new();
    app.replace_state(placement_state());
    let table = render_text(&app, 150, 40);
    assert!(table.contains("Place"), "{table}");
    let has_symbol = |needle: &str, symbol: &str| {
        table.lines().any(|line| {
            line.contains(needle) && line.split_whitespace().any(|token| token == symbol)
        })
    };
    assert!(has_symbol("USB Stick", "E"), "{table}");
    assert!(has_symbol("Integrated", "I"), "{table}");
    assert!(has_symbol("Root Hub", "R"), "{table}");
    assert!(has_symbol("USB Dock", "?"), "{table}");
    press(&mut app, KeyCode::Char('t'));
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Char('i'));
    let details = render_text(&app, 150, 60);
    assert!(details.contains("Placement: internal device on a direct port"));
    assert!(details.contains("USBGuard connect type hardwired"));
    assert!(details.contains("sysfs removable fixed"));
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Up);
    let details = render_text(&app, 150, 60);
    assert!(details.contains("Placement: external device on a direct port"));
    assert!(details.contains("USBGuard connect type hotplug"));
}

#[test]
fn devices_place_column_stays_visible_and_hides_vid_on_narrow_tables() {
    let mut app = App::new();
    app.replace_state(placement_state());
    let narrow = render_text(&app, 60, 16);
    assert!(narrow.contains("Place"), "{narrow}");
    assert!(!narrow.contains("VID:PID"), "{narrow}");
    let wide = render_text(&app, 150, 40);
    assert!(wide.contains("Place"));
    assert!(wide.contains("VID:PID"));
}

#[test]
fn search_filters_devices_tree_and_restores_on_escape() {
    let mut app = App::new();
    app.replace_state(topology_state());
    press(&mut app, KeyCode::Char('/'));
    assert_eq!(
        app.modal().map(crate::ui::modal::Modal::kind),
        Some("search")
    );
    for character in "Keyboard".chars() {
        press(&mut app, KeyCode::Char(character));
    }
    assert_eq!(app.visible_devices().len(), 1);
    press(&mut app, KeyCode::Enter);
    assert!(app.modal().is_none());
    assert!(app.search_active());
    assert_eq!(app.topology_selected_path(), Some("1-2.1.2"));
    let text = render_text(&app, 190, 40);
    assert!(text.contains("search \"Keyboard\""));
    assert!(text.contains("Synthetic USB Keyboard"));
    assert!(text.contains("Synthetic USB Hub"), "{text}");
    assert!(!text.contains("Synthetic USB Receiver"));
    press(&mut app, KeyCode::Esc);
    assert!(!app.search_active());
    let restored = render_text(&app, 190, 40);
    assert!(restored.contains("Synthetic USB Receiver"));
}

#[test]
fn search_filters_events_rules_diagnostics_and_respects_masking() {
    let mut state = ready_state();
    state.record_event(BackendEvent::ExceptionMessage {
        context: "searchable exception".to_owned(),
        object: "object".to_owned(),
        reason: "reason".to_owned(),
    });
    state.replace_rules(vec![RawRule {
        id: crate::domain::identity::RuleId::new(3),
        text: "reject name \"Keyboard\" serial \"RULE-SERIAL-SECRET\"".to_owned(),
    }]);
    let mut app = App::new();
    app.replace_state(state);
    press(&mut app, KeyCode::Char('2'));
    press(&mut app, KeyCode::Char('/'));
    for character in "exception".chars() {
        press(&mut app, KeyCode::Char(character));
    }
    press(&mut app, KeyCode::Enter);
    let events = render_text(&app, 130, 30);
    assert!(events.contains("exception"));
    assert!(events.contains("Events (1/1)"));
    press(&mut app, KeyCode::Esc);
    app.set_search_query("RULE-SERIAL-SECRET".to_owned());
    press(&mut app, KeyCode::Char('3'));
    let masked = render_text(&app, 130, 30);
    assert!(masked.contains("No rules match search."));
    press(&mut app, KeyCode::Char('v'));
    let revealed = render_text(&app, 130, 30);
    assert!(revealed.contains("RULE-SERIAL-SECRET"));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Char('/'));
    for character in "Polkit".chars() {
        press(&mut app, KeyCode::Char(character));
    }
    press(&mut app, KeyCode::Enter);
    let diagnostics = render_text(&app, 130, 40);
    assert!(diagnostics.contains("Authorization:"));
    assert!(diagnostics.contains("Polkit guidance:"));
    assert!(!diagnostics.contains("Backend:"));
}

#[test]
fn devices_view_masks_sensitive_fields_and_shows_disabled_permanent_actions() {
    let mut app = App::new();
    app.replace_state(ready_state());
    let text = render_text(&app, 120, 30);
    assert!(!text.contains("READ ONLY"));
    assert!(text.contains("Devices (2) | tree"));
    assert!(text.contains("Keyboard"));
    assert!(text.contains("Inspector"));
    assert!(text.contains("Permanent actions"));
    assert!(text.contains("persistence"));
    assert!(text.contains("Serial: <masked>"));
    assert!(text.contains("Hash: <masked>"));
    assert!(text.contains("Parent hash: <masked>"));
    assert_no_secrets(&text);
}

#[test]
fn explicit_reveal_shows_sensitive_fields_and_tab_change_hides_them() {
    let mut app = App::new();
    app.replace_state(ready_state());
    press(&mut app, KeyCode::Char('v'));
    assert!(app.reveal_sensitive());
    let text = render_text(&app, 120, 30);
    assert!(text.contains("SENSITIVE VALUES REVEALED"));
    assert!(text.contains("DEVICE-SERIAL-SECRET"));
    assert!(text.contains("0123456789abcdef0123456789abcdef"));
    assert!(text.contains("PARENT-SECRET"));
    press(&mut app, KeyCode::Char('2'));
    assert!(!app.reveal_sensitive());
    press(&mut app, KeyCode::Char('1'));
    let hidden = render_text(&app, 120, 30);
    assert_no_secrets(&hidden);
}

#[test]
fn rules_view_masks_raw_rule_text_and_exposes_provenance() {
    let mut app = App::new();
    app.replace_state(ready_state());
    press(&mut app, KeyCode::Char('3'));
    let text = render_text(&app, 120, 30);
    assert!(text.contains("Rules (1)"));
    assert!(text.contains("<masked>"));
    assert!(text.contains("unknown"));
    assert!(text.contains("existing persistence: unknown"));
    assert_no_secrets(&text);

    let state = session_rule_state();
    let mut app = App::new();
    app.replace_state(state);
    press(&mut app, KeyCode::Char('3'));
    press(&mut app, KeyCode::Char('v'));
    let revealed = render_text(&app, 120, 30);
    assert!(revealed.contains("SESSION-RULE-SECRET"));
    assert!(revealed.contains("session"));
}

#[test]
fn events_and_diagnostics_mask_sensitive_details_and_show_history_gaps() {
    let mut state = ready_state();
    state.record_event(BackendEvent::ExceptionMessage {
        context: "device serial \"EVENT-SECRET\"".to_owned(),
        object: "hash \"EVENTHASH\"".to_owned(),
        reason: "failure".to_owned(),
    });
    let mut app = App::new();
    app.replace_state(state);
    press(&mut app, KeyCode::Char('2'));
    let text = render_text(&app, 140, 30);
    assert!(!text.contains("EVENT-SECRET"));
    assert!(!text.contains("EVENTHASH"));
    assert!(text.contains("<masked>"));
    assert_no_secrets(&text);

    let mut state = ready_state();
    for index in 0..(crate::domain::state::EVENT_HISTORY_CAPACITY + 2) {
        state.record_event(BackendEvent::ExceptionMessage {
            context: "test".to_owned(),
            object: format!("object-{index}"),
            reason: "reason".to_owned(),
        });
    }
    assert_eq!(state.events_dropped(), 2);
    app.replace_state(state);
    press(&mut app, KeyCode::Char('2'));
    let gap = render_text(&app, 140, 30);
    assert!(gap.contains("History gap: 2 older event(s) omitted"));

    let mut state = ready_state();
    state.set_error("serial \"ERR-SECRET\" hash \"ERRHASH\"");
    let mut app = App::new();
    app.replace_state(state);
    press(&mut app, KeyCode::Char('4'));
    let diagnostics = render_text(&app, 140, 36);
    assert!(!diagnostics.contains("ERR-SECRET"));
    assert!(!diagnostics.contains("ERRHASH"));
    assert!(diagnostics.contains("Guarded temporary mutations enabled"));
    assert!(diagnostics.contains("1 probed reject rule(s), 0 with candidate devices"));
    assert!(diagnostics.contains("Mutation hold: none"));
    assert!(diagnostics.contains("masked by default"));
    assert_no_secrets(&diagnostics);
}

#[test]
fn rules_empty_state_distinguishes_fresh_and_stale_data() {
    let mut state = ready_state();
    state.replace_rules(vec![]);
    state.set_reject_analysis(crate::ui::test_support::clear_analysis());
    let mut app = App::new();
    app.replace_state(state.clone());
    press(&mut app, KeyCode::Char('3'));
    assert!(render_text(&app, 100, 24).contains("No policy rules reported."));

    state.mark_rules_stale("permission denied");
    app.replace_state(state);
    assert!(
        render_text(&app, 100, 24).contains("No fresh rule data: waiting for D-Bus or permission.")
    );
}

#[test]
fn small_terminal_notice_and_connecting_footer() {
    let app = App::new();
    let tiny = render_text(&app, 39, 9);
    assert!(tiny.contains("Terminal too small"));
    assert!(tiny.contains("40x10"));
    assert!(!render_text(&app, 40, 10).contains("Terminal too small"));
    let mut app = App::new();
    app.state_mut().set_connecting();
    let text = render_text(&app, 80, 24);
    assert!(text.contains("Connecting to the USBGuard D-Bus service"));
    assert!(!text.contains("D-Bus disconnected"));
    let compact = render_text(&app, 80, 12);
    assert!(compact.contains("Connecting to USBGuard..."));
    assert!(compact.contains("? Help"));
}

#[test]
fn inspector_is_reachable_and_scrollable_at_minimum_size() {
    let mut app = App::new();
    app.replace_state(ready_state());
    let table = render_text(&app, 60, 16);
    assert!(table.contains("Devices (2) | tree"));
    press(&mut app, KeyCode::Char('i'));
    let inspector = render_text(&app, 60, 16);
    assert!(inspector.contains("Inspector"));
    assert!(inspector.contains("Session ID"));
    assert!(inspector.contains("? Help"));
    for _ in 0..8 {
        press(&mut app, KeyCode::PageDown);
    }
    let scrolled = render_text(&app, 60, 16);
    assert!(scrolled.contains("persistent identity") || scrolled.contains("USBGuard evaluation"));
    assert_no_secrets(&inspector);
    assert_no_secrets(&scrolled);
}

#[test]
fn device_confirmation_modal_shows_bound_facts_candidates_reject_and_privacy() {
    let state = candidate_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    app.apply_offer(Ok(device_offer(&state, DeviceAction::Block)));
    let text = render_text(&app, 100, 36);
    assert!(text.contains("Confirm temporary action"));
    assert!(text.contains("[ Cancel ]"));
    assert!(text.contains("Confirm"));
    assert!(text.contains("Temporary BLOCK on device #1"));
    assert!(text.contains("Scope: temporary"));
    assert!(text.contains("Target device"));
    assert!(text.contains("Serial: <masked>"));
    assert!(text.contains("Hash: <masked>"));
    assert!(text.contains("Parent hash: <masked>"));
    assert!(text.contains("candidate reject rules: 3"));
    assert!(text.contains("reject rule #4 -> device #2 target allow"));
    assert!(text.contains("Permanent device actions are disabled"));
    assert!(text.contains("expires in"));
    assert!(text.contains("Tab focus"));
    assert_no_secrets(&text);

    press(&mut app, KeyCode::Char('v'));
    let revealed = render_text(&app, 100, 36);
    assert!(revealed.contains("DEVICE-SERIAL-SECRET"));
    assert!(revealed.contains("SENSITIVE VALUES REVEALED"));
}

#[test]
fn rule_removal_modal_requires_exact_id_and_shows_candidate_limitation() {
    let state = session_rule_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    app.apply_offer(Ok(rule_offer(&state)));
    let text = render_text(&app, 100, 36);
    assert!(text.contains("Confirm rule removal"));
    assert!(text.contains("Confirm (need ID)"));
    assert!(text.contains("Rule ID: _ (need 9)"));
    assert!(text.contains("Persistence is UNKNOWN"));
    assert!(text.contains("session-added provenance"));
    assert!(text.contains("device #2 target allow"));
    assert!(text.contains("selector matches only"));
    assert!(!text.contains("SESSION-RULE-SECRET"));

    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('9'));
    press(&mut app, KeyCode::Enter);
    let enabled = render_text(&app, 100, 36);
    assert!(enabled.contains("[ Confirm ]"));
}

#[test]
fn modal_buttons_remain_visible_at_minimum_terminal_size() {
    let state = ready_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    app.apply_offer(Ok(device_offer(&state, DeviceAction::Block)));
    let text = render_text(&app, 60, 16);
    assert!(text.contains("Cancel"));
    assert!(text.contains("Confirm"));
    assert!(text.contains("Tab focus"));
    assert!(text.contains("expires in"));
}

#[test]
fn outcome_modals_present_all_outcome_classes_without_persistence_claims() {
    let cases = [
        (MutationOutcome::NotApplied, "NOT APPLIED", "No retry"),
        (
            MutationOutcome::Accepted,
            "ACCEPTED, AWAITING RECONCILIATION",
            "Acceptance is not proof",
        ),
        (
            MutationOutcome::ObservedApplied,
            "OBSERVED APPLIED",
            "does not claim persistence",
        ),
        (
            MutationOutcome::RemovedObserved,
            "REMOVAL OBSERVED",
            "Persistence unknown",
        ),
        (MutationOutcome::Conflict, "CONFLICT", "contradicted"),
        (
            MutationOutcome::OutcomeUnknown,
            "OUTCOME UNKNOWN",
            "delayed authorization",
        ),
    ];
    for (outcome, heading, detail) in cases {
        let mut app = App::new();
        app.replace_state(ready_state());
        app.apply_operation(Ok(report(outcome, 12)));
        let text = render_text(&app, 110, 40);
        assert!(
            text.contains(heading),
            "{outcome:?} missing heading\n{text}"
        );
        assert!(text.contains(detail), "{outcome:?} missing detail\n{text}");
    }
}

#[test]
fn outcome_modal_masks_failure_and_error_details_and_shows_hold_state() {
    let mut report_value = report(MutationOutcome::OutcomeUnknown, 12);
    report_value.failure = Some(MutationFailure::PermissionDenied(
        "serial \"FAIL-SECRET\"".to_owned(),
    ));
    report_value.ambiguity = Some(MutationUncertainty::TimeoutAfterDispatch(
        "hash \"TIMEOUT-SECRET\"".to_owned(),
    ));
    let mut app = App::new();
    app.replace_state(ready_state());
    app.apply_hold(Some(hold(false)));
    app.apply_operation(Ok(report_value));
    let text = render_text(&app, 110, 40);
    assert!(!text.contains("FAIL-SECRET"));
    assert!(!text.contains("TIMEOUT-SECRET"));
    assert!(text.contains("<masked>"));
    assert!(text.contains("OUTCOME UNKNOWN"));
    assert!(text.contains("Mutation hold"));
    assert!(text.contains("Acknowledge (wait)"));

    let mut app = App::new();
    app.replace_state(ready_state());
    app.apply_operation(Err(EngineError::Guard(
        crate::domain::action_guard::GuardError::OfferInvalidated,
    )));
    let refused = render_text(&app, 100, 30);
    assert!(refused.contains("Operation refused"));
    assert!(refused.contains("Nothing was sent"));
    assert!(refused.contains("OfferInvalidated") || refused.contains("invalidated"));
}

#[test]
fn hold_modal_and_help_modal_render_reconciliation_state() {
    let mut app = App::new();
    app.replace_state(ready_state());
    app.apply_hold(Some(hold(false)));
    press(&mut app, KeyCode::Char('h'));
    let waiting = render_text(&app, 100, 30);
    assert!(waiting.contains("Mutation hold active"));
    assert!(waiting.contains("not yet reconciled"));
    assert!(waiting.contains("Acknowledge (wait)"));
    app.apply_hold(Some(hold(true)));
    press(&mut app, KeyCode::Char('h'));
    let reconciled = render_text(&app, 100, 30);
    assert!(reconciled.contains("Reconciled revision"));
    assert!(reconciled.contains("Acknowledge hold"));

    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('?'));
    let help = render_text(&app, 100, 36);
    assert!(help.contains("Keyboard help"));
    assert!(help.contains("Temporary allow"));
    let mut saw_permanent = help.contains("Permanent device actions are disabled");
    for _ in 0..20 {
        if saw_permanent {
            break;
        }
        press(&mut app, KeyCode::PageDown);
        saw_permanent =
            render_text(&app, 100, 36).contains("Permanent device actions are disabled");
    }
    assert!(saw_permanent);
}

#[test]
fn diagnostics_reports_candidate_device_counts_and_hold_state() {
    let mut app = App::new();
    app.replace_state(candidate_state());
    press(&mut app, KeyCode::Char('4'));
    let text = render_text(&app, 140, 40);
    assert!(text.contains("2 probed reject rule(s), 2 with candidate devices"));
    assert!(text.contains("Mutation hold: none"));
}

#[test]
fn app_debug_output_does_not_contain_secrets_even_with_modal_and_reveal() {
    let state = ready_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    app.apply_offer(Ok(device_offer(&state, DeviceAction::Block)));
    press(&mut app, KeyCode::Char('v'));
    let debug = format!("{app:?}");
    assert_no_secrets(&debug);

    let mut failure_report = report(MutationOutcome::OutcomeUnknown, 12);
    failure_report.failure = Some(MutationFailure::PermissionDenied(
        "serial \"DEBUG-ERROR-SECRET\"".to_owned(),
    ));
    app.apply_operation(Ok(failure_report));
    let debug = format!("{app:?}");
    assert!(!debug.contains("DEBUG-ERROR-SECRET"));
    assert!(!debug.contains("DEVICE-SERIAL-SECRET"));
}

#[test]
fn selection_is_preserved_when_earlier_devices_are_inserted() {
    let mut app = App::new();
    app.replace_state(ready_state());
    press(&mut app, KeyCode::Char('t'));
    press(&mut app, KeyCode::Up);
    assert_eq!(app.selected_device(), 1);
    let mut expanded = ready_state();
    expanded.replace_devices(vec![
        crate::domain::backend::RawDevice {
            id: DeviceId::new(0),
            rule: "allow id 0000:0001 name \"Root\"".to_owned(),
            metadata: None,
        },
        crate::domain::backend::RawDevice {
            id: DeviceId::new(1),
            rule: "allow id 1d6b:0002 name \"Keyboard\"".to_owned(),
            metadata: None,
        },
        crate::domain::backend::RawDevice {
            id: DeviceId::new(2),
            rule: "allow id 7777:8888 name \"Storage\"".to_owned(),
            metadata: None,
        },
    ]);
    app.replace_state(expanded);
    assert_eq!(app.selected_device(), 2);
}

#[test]
fn reveal_indicator_survives_notices_and_applies_to_events_and_diagnostics() {
    let mut app = App::new();
    app.replace_state(ready_state());
    press(&mut app, KeyCode::Char('3'));
    press(&mut app, KeyCode::Char('v'));
    press(&mut app, KeyCode::Char('x'));
    let rules = render_text(&app, 120, 30);
    assert!(rules.contains("RULE-SERIAL-SECRET"));
    assert!(rules.contains("REVEALED"));
    assert!(rules.contains("Rule removal disabled"));

    let mut state = ready_state();
    state.record_event(BackendEvent::ExceptionMessage {
        context: "device serial \"EVENT-REVEAL-SECRET\"".to_owned(),
        object: "hash \"EVENTHASH\"".to_owned(),
        reason: "failure".to_owned(),
    });
    let mut app = App::new();
    app.replace_state(state);
    press(&mut app, KeyCode::Char('2'));
    press(&mut app, KeyCode::Char('v'));
    let events = render_text(&app, 140, 30);
    assert!(events.contains("EVENT-REVEAL-SECRET"));
    assert!(events.contains("REVEALED"));

    let mut state = ready_state();
    state.set_error("serial \"ERR-REVEAL-SECRET\" hash \"ERRHASH\"");
    let mut app = App::new();
    app.replace_state(state);
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Char('v'));
    let diagnostics = render_text(&app, 140, 36);
    assert!(diagnostics.contains("ERR-REVEAL-SECRET"));
    assert!(diagnostics.contains("REVEALED for this view"));
}

#[test]
fn events_navigation_follows_newest_first_display_order() {
    let mut state = ready_state();
    for index in 0..2 {
        state.record_event(BackendEvent::ExceptionMessage {
            context: format!("event {index}"),
            object: "object".to_owned(),
            reason: "reason".to_owned(),
        });
    }
    let mut app = App::new();
    app.replace_state(state);
    press(&mut app, KeyCode::Char('2'));
    let newest = app.selected_event_sequence().expect("selected event");
    press(&mut app, KeyCode::Down);
    let older = app.selected_event_sequence().expect("selected event");
    assert!(older < newest);
    press(&mut app, KeyCode::Up);
    assert_eq!(app.selected_event_sequence(), Some(newest));
}

#[test]
fn clearing_search_restores_tree_selection_and_filtered_keys_stay_visible() {
    let mut app = App::new();
    app.replace_state(topology_state());
    app.set_search_query("zzzz-no-match".to_owned());
    assert_eq!(app.topology_selected_path(), None);
    let empty = render_text(&app, 150, 35);
    assert!(empty.contains("No devices match search"));
    press(&mut app, KeyCode::Esc);
    assert!(app.topology_selected_path().is_some());

    app.set_search_query("Keyboard".to_owned());
    assert_eq!(app.topology_selected_path(), Some("1-2.1.2"));
    press(&mut app, KeyCode::Left);
    assert_eq!(app.topology_selected_path(), Some("1-2.1"));
    press(&mut app, KeyCode::Right);
    assert_eq!(app.topology_selected_path(), Some("1-2.1.2"));
    let collapsed = app.topology_collapsed().clone();
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(app.topology_collapsed(), &collapsed);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.topology_collapsed(), &collapsed);
    assert!(app.topology_selected_path().is_some());
}

#[test]
fn vertical_terminal_moves_device_info_below_devices() {
    use crate::ui::views::devices::{DevicesLayout, choose_layout};
    use ratatui::layout::Rect;

    assert_eq!(
        choose_layout(Rect::new(0, 0, 50, 90), false),
        DevicesLayout::SplitVertical
    );
    assert_eq!(
        choose_layout(Rect::new(0, 0, 160, 40), false),
        DevicesLayout::SplitHorizontal
    );
    assert_eq!(
        choose_layout(Rect::new(0, 0, 60, 16), false),
        DevicesLayout::TableOnly
    );
    assert_eq!(
        choose_layout(Rect::new(0, 0, 60, 16), true),
        DevicesLayout::FullInspector
    );
    let mut app = App::new();
    app.replace_state(placement_state());
    let portrait = render_text(&app, 70, 100);
    let table_line = portrait
        .lines()
        .position(|line| line.contains("Devices ("))
        .expect("devices panel");
    let inspector_line = portrait
        .lines()
        .position(|line| line.contains("Inspector"))
        .expect("inspector panel");
    assert!(inspector_line > table_line, "{portrait}");
    let landscape = render_text(&app, 150, 40);
    let inspector_line = landscape
        .lines()
        .position(|line| line.contains("Inspector"))
        .expect("inspector panel");
    assert!(
        landscape
            .lines()
            .nth(inspector_line)
            .unwrap()
            .contains("Devices ("),
        "{landscape}"
    );
}

#[test]
fn devices_default_order_puts_external_top_and_internal_bottom() {
    let mut app = App::new();
    app.replace_state(placement_state());
    let ordered: Vec<DeviceId> = app
        .visible_devices()
        .iter()
        .map(|device| device.id)
        .collect();
    assert_eq!(
        ordered,
        vec![
            DeviceId::new(3),
            DeviceId::new(5),
            DeviceId::new(4),
            DeviceId::new(2),
            DeviceId::new(1)
        ]
    );
    press(&mut app, KeyCode::Char('t'));
    let text = render_text(&app, 160, 45);
    let row_position = |needle: &str| {
        text.lines()
            .position(|line| {
                line.contains(needle) && (line.contains("allow") || line.contains("block"))
            })
            .unwrap_or_else(|| panic!("row not found: {needle}\n{text}"))
    };
    let stick = row_position("USB Stick");
    let dock = row_position("USB Dock");
    let child = row_position("Dock Keyboard");
    let camera = row_position("Integrated Camera");
    let root = row_position("Root Hub");
    assert!(stick < child, "{text}");
    assert!(child < dock, "{text}");
    assert!(dock < camera, "{text}");
    assert!(camera < root, "{text}");
}
