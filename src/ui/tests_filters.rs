use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use std::collections::BTreeMap;

use crate::domain::action_guard::DeviceAction;
use crate::domain::backend::{BackendEvent, RawDevice};
use crate::domain::device::AuthorizationTarget;
use crate::domain::identity::{ConnectionGeneration, DeviceId, RuleId};
use crate::domain::state::ReadOnlyState;
use crate::ui::app::App;
use crate::ui::filter::{
    AttachmentFilter, DeviceFilterState, DeviceSort, PlacementFilter, RejectFilter, SortDirection,
    StatusFilter,
};
use crate::ui::tab_filter::{
    EventFilterState, EventTargetFilter, RuleFilterState, RulePersistenceFilter,
    RuleProvenanceFilter, RuleTargetFilter,
};
use crate::ui::test_support::{
    candidate_state, device_offer_for, placement_state, ready_state, session_rule_state,
};
use crate::ui::{render, session::UsbGuardCli, views::topology};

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

fn table_header(text: &str) -> &str {
    text.lines()
        .find(|line| line.contains("Place") && line.contains("Status"))
        .expect("table header")
}

#[test]
fn device_filter_modal_filters_live_and_esc_clears() {
    let mut app = App::new();
    app.replace_state(placement_state());
    press(&mut app, KeyCode::Char('f'));
    assert_eq!(
        app.modal().map(crate::ui::modal::Modal::kind),
        Some("device_filter")
    );
    let initial = render_text(&app, 100, 30);
    assert!(initial.contains("Filter Devices"));
    assert!(initial.contains("Matches: 5 of 5 device(s)."));
    press(&mut app, KeyCode::Right);
    let external = render_text(&app, 100, 30);
    assert!(
        external.contains("Matches: 2 of 5 device(s)."),
        "{external}"
    );
    press(&mut app, KeyCode::Enter);
    assert!(app.device_filters_active());
    let visible: Vec<DeviceId> = app
        .visible_devices()
        .iter()
        .map(|device| device.id)
        .collect();
    assert_eq!(visible, vec![DeviceId::new(3), DeviceId::new(5)]);
    let filtered = render_text(&app, 130, 32);
    assert!(
        filtered.contains("Devices (2/5) | tree | Place E"),
        "{filtered}"
    );
    assert!(filtered.contains("USB Stick"));
    assert!(!filtered.contains("Integrated Camera"));

    press(&mut app, KeyCode::Esc);
    assert!(!app.device_filters_active());
    assert_eq!(app.visible_devices().len(), 5);
}

#[test]
fn device_filter_by_attachment_and_sort_controls() {
    let mut app = App::new();
    app.replace_state(placement_state());
    app.set_device_filter(DeviceFilterState {
        attachment: AttachmentFilter::HubOrDock,
        ..DeviceFilterState::default()
    });
    let visible: Vec<DeviceId> = app
        .visible_devices()
        .iter()
        .map(|device| device.id)
        .collect();
    assert_eq!(visible, vec![DeviceId::new(5)]);

    app.set_device_filter(DeviceFilterState {
        sort: DeviceSort::Id,
        direction: SortDirection::Descending,
        ..DeviceFilterState::default()
    });
    let visible: Vec<DeviceId> = app
        .visible_devices()
        .iter()
        .map(|device| device.id)
        .collect();
    assert_eq!(
        visible,
        vec![
            DeviceId::new(5),
            DeviceId::new(4),
            DeviceId::new(3),
            DeviceId::new(2),
            DeviceId::new(1),
        ]
    );
    let text = render_text(&app, 130, 32);
    assert!(text.contains("Sort ID Descending"), "{text}");

    app.set_device_filter(DeviceFilterState::default());
    assert_eq!(
        app.visible_devices()
            .iter()
            .map(|device| device.id)
            .collect::<Vec<_>>(),
        vec![
            DeviceId::new(3),
            DeviceId::new(5),
            DeviceId::new(4),
            DeviceId::new(2),
            DeviceId::new(1),
        ]
    );
    press(&mut app, KeyCode::Char('o'));
    assert!(app.notice().unwrap().contains("I first"));
    assert_eq!(
        app.visible_devices()
            .iter()
            .map(|device| device.id)
            .collect::<Vec<_>>(),
        vec![
            DeviceId::new(2),
            DeviceId::new(4),
            DeviceId::new(5),
            DeviceId::new(3),
            DeviceId::new(1),
        ]
    );
    press(&mut app, KeyCode::Char('o'));
    assert!(app.notice().unwrap().contains("E first"));
}

#[test]
fn device_column_presets_cycle_and_adjust_visibility() {
    let mut app = App::new();
    app.replace_state(placement_state());
    let auto_narrow = render_text(&app, 80, 24);
    assert!(!table_header(&auto_narrow).contains("VID:PID"));
    press(&mut app, KeyCode::Char('c'));
    assert!(app.notice().unwrap().contains("Compact"));
    let compact = render_text(&app, 150, 40);
    let compact_header = table_header(&compact);
    assert!(compact_header.contains("Place"));
    assert!(!compact_header.contains("VID:PID"));
    assert!(!compact_header.contains("Port"));
    assert!(compact.contains("Cols Compact"));
    press(&mut app, KeyCode::Char('c'));
    assert!(app.notice().unwrap().contains("Wide"));
    let wide = render_text(&app, 80, 24);
    assert!(table_header(&wide).contains("VID:PID"));
    assert!(wide.contains("Cols Wide"));
    press(&mut app, KeyCode::Char('c'));
    assert!(app.notice().unwrap().contains("Auto"));
    let auto_wide = render_text(&app, 150, 40);
    assert!(table_header(&auto_wide).contains("VID:PID"));
}

#[test]
fn device_filter_tree_keeps_context_rows_marked() {
    let mut app = App::new();
    app.replace_state(placement_state());
    app.set_device_filter(DeviceFilterState {
        placement: PlacementFilter::External,
        ..DeviceFilterState::default()
    });
    let rows = topology::tree_rows(&app);
    let root = rows
        .iter()
        .find(|row| row.node.label.contains("Root Hub"))
        .expect("root context row");
    assert!(root.context);
    let stick = rows
        .iter()
        .find(|row| row.node.label.contains("USB Stick"))
        .expect("external match");
    assert!(!stick.context);
    assert!(!rows.iter().any(|row| row.node.label.contains("Integrated")));
    let text = render_text(&app, 150, 40);
    assert!(text.contains("Place E"));
    assert!(text.contains("USB Stick"));
    assert!(!text.contains("Integrated Camera"));
}

#[test]
fn esc_clears_search_then_filter_then_inspector() {
    let mut app = App::new();
    app.replace_state(placement_state());
    press(&mut app, KeyCode::Char('i'));
    assert!(app.show_inspector());
    app.set_search_query("usb".to_owned());
    app.set_device_filter(DeviceFilterState {
        placement: PlacementFilter::External,
        ..DeviceFilterState::default()
    });
    press(&mut app, KeyCode::Esc);
    assert!(!app.search_active());
    assert!(app.device_filters_active());
    press(&mut app, KeyCode::Esc);
    assert!(!app.device_filters_active());
    assert!(app.show_inspector());
    press(&mut app, KeyCode::Esc);
    assert!(!app.show_inspector());
}

#[test]
fn placements_are_shown_in_action_confirmation_and_warning() {
    let state = placement_state();
    let mut app = App::new().with_usbguard_cli(UsbGuardCli::from_version("1.1.4"));
    app.replace_state(state.clone());
    press(&mut app, KeyCode::Char('t'));
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Char('a'));
    app.apply_offer(Ok(device_offer_for(
        &state,
        DeviceId::new(2),
        DeviceAction::Allow,
    )));
    let offer = render_text(&app, 110, 45);
    assert!(
        offer.contains("Placement: internal device on a direct port"),
        "{offer}"
    );
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('A'));
    let warning = render_text(&app, 110, 45);
    assert!(
        warning.contains("Placement: internal device on a direct port"),
        "{warning}"
    );
}

#[test]
fn device_filter_status_and_reject_columns_and_modal_clear() {
    let mut app = App::new();
    app.replace_state(candidate_state());
    app.set_device_filter(DeviceFilterState {
        status: StatusFilter::Allow,
        reject: RejectFilter::Candidate,
        ..DeviceFilterState::default()
    });
    assert_eq!(app.visible_devices().len(), 2);
    app.set_device_filter(DeviceFilterState {
        status: StatusFilter::Block,
        ..DeviceFilterState::default()
    });
    assert!(app.visible_devices().is_empty());
    let empty = render_text(&app, 120, 30);
    assert!(
        empty.contains("No devices match the active filter."),
        "{empty}"
    );

    app.set_device_filter(DeviceFilterState::default());
    press(&mut app, KeyCode::Char('f'));
    press(&mut app, KeyCode::Right);
    let changed = render_text(&app, 100, 30);
    assert!(changed.contains("Matches: 0 of 2 device(s)."), "{changed}");
    press(&mut app, KeyCode::Char('c'));
    let cleared = render_text(&app, 100, 30);
    assert!(cleared.contains("Matches: 2 of 2 device(s)."), "{cleared}");
    press(&mut app, KeyCode::Esc);
    assert!(!app.device_filters_active());
}

#[test]
fn event_filter_modal_filters_by_presence_and_esc_order() {
    let mut state = ready_state();
    state.record_event(BackendEvent::ExceptionMessage {
        context: "test".to_owned(),
        object: "object".to_owned(),
        reason: "failure".to_owned(),
    });
    state.record_event(BackendEvent::DevicePolicyChanged {
        id: DeviceId::new(1),
        target_old: AuthorizationTarget::Allow,
        target_new: AuthorizationTarget::Block,
        device_rule: "block id 1d6b:0002".to_owned(),
        rule_id: RuleId::new(3),
        attributes: BTreeMap::new(),
    });
    let mut app = App::new();
    app.replace_state(state);
    press(&mut app, KeyCode::Char('2'));
    press(&mut app, KeyCode::Char('f'));
    assert_eq!(
        app.modal().map(crate::ui::modal::Modal::kind),
        Some("event_filter")
    );
    let modal = render_text(&app, 100, 30);
    assert!(modal.contains("Filter Events"), "{modal}");
    assert!(modal.contains("Matches: 2 of 2 event(s)."));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Right);
    let with_device = render_text(&app, 100, 30);
    assert!(
        with_device.contains("Matches: 1 of 2 event(s)."),
        "{with_device}"
    );
    press(&mut app, KeyCode::Right);
    let without_device = render_text(&app, 100, 30);
    assert!(
        without_device.contains("Matches: 1 of 2 event(s)."),
        "{without_device}"
    );
    press(&mut app, KeyCode::Enter);
    assert!(app.event_filters_active());
    let visible = app.visible_events();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].kind, crate::domain::state::EventKind::Exception);
    let text = render_text(&app, 130, 30);
    assert!(text.contains("Events (1/2)"), "{text}");
    assert!(text.contains("Device Without"), "{text}");

    app.set_event_filter(EventFilterState {
        target: EventTargetFilter::Block,
        ..EventFilterState::default()
    });
    assert_eq!(app.visible_events().len(), 1);
    app.set_search_query("exception".to_owned());
    press(&mut app, KeyCode::Esc);
    assert!(!app.search_active());
    assert!(app.event_filters_active());
    press(&mut app, KeyCode::Esc);
    assert!(!app.event_filters_active());
    assert_eq!(app.visible_events().len(), 2);
}

#[test]
fn rule_filter_modal_filters_columns_and_empty_state() {
    let mut app = App::new();
    app.replace_state(ready_state());
    press(&mut app, KeyCode::Char('3'));
    press(&mut app, KeyCode::Char('f'));
    assert_eq!(
        app.modal().map(crate::ui::modal::Modal::kind),
        Some("rule_filter")
    );
    let modal = render_text(&app, 100, 30);
    assert!(modal.contains("Filter Rules"), "{modal}");
    assert!(modal.contains("Matches: 1 of 1 rule(s)."));
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Enter);
    assert!(app.rule_filters_active());
    assert_eq!(app.visible_rules().len(), 1);
    let filtered = render_text(&app, 120, 30);
    assert!(filtered.contains("Target reject"), "{filtered}");
    assert!(filtered.contains("Rules (1/1)"), "{filtered}");

    app.set_rule_filter(RuleFilterState {
        target: RuleTargetFilter::Reject,
        persistence: RulePersistenceFilter::Temporary,
        ..RuleFilterState::default()
    });
    assert!(app.visible_rules().is_empty());
    let empty = render_text(&app, 120, 30);
    assert!(
        empty.contains("No rules match the active filter."),
        "{empty}"
    );
    press(&mut app, KeyCode::Esc);
    assert!(!app.rule_filters_active());
    assert_eq!(app.visible_rules().len(), 1);

    let mut state = session_rule_state();
    state.set_reject_analysis(crate::ui::test_support::clear_analysis());
    app.replace_state(state);
    app.set_rule_filter(RuleFilterState {
        provenance: RuleProvenanceFilter::Session,
        ..RuleFilterState::default()
    });
    assert_eq!(app.visible_rules().len(), 1);
}

#[test]
fn inspector_shows_recent_events_for_selected_device() {
    let mut state = ready_state();
    state.record_event(BackendEvent::DevicePolicyChanged {
        id: DeviceId::new(1),
        target_old: AuthorizationTarget::Allow,
        target_new: AuthorizationTarget::Block,
        device_rule: "block id 1d6b:0002".to_owned(),
        rule_id: RuleId::new(3),
        attributes: BTreeMap::new(),
    });
    let mut app = App::new();
    app.replace_state(state);
    let text = render_text(&app, 150, 70);
    assert!(text.contains("Recent events"), "{text}");
    assert!(text.contains("policy-changed"), "{text}");
    assert!(text.contains("allow -> block"), "{text}");
    assert!(text.contains("rule #3"), "{text}");
}

#[test]
fn filtered_tree_fold_keys_stay_inactive_and_context_actions_are_blocked() {
    let mut app = App::new();
    app.replace_state(placement_state());
    app.set_device_filter(DeviceFilterState {
        placement: PlacementFilter::External,
        ..DeviceFilterState::default()
    });
    press(&mut app, KeyCode::Up);
    assert_eq!(app.topology_selected_path(), Some("usb1"));
    let collapsed = app.topology_collapsed().clone();
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(app.topology_collapsed(), &collapsed);
    assert_eq!(
        app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE)),
        crate::ui::UiAction::None
    );
    assert!(app.notice().unwrap().contains("context only"));
    press(&mut app, KeyCode::Right);
    assert_eq!(app.topology_selected_path(), Some("1-3"));
    press(&mut app, KeyCode::Esc);
    assert!(!app.device_filters_active());
}

#[test]
fn list_full_inspector_hides_filtered_out_device_and_filters_mix_messages() {
    let mut app = App::new();
    app.replace_state(placement_state());
    press(&mut app, KeyCode::Char('t'));
    press(&mut app, KeyCode::Char('i'));
    app.set_device_filter(DeviceFilterState {
        placement: PlacementFilter::RootHub,
        status: StatusFilter::Block,
        ..DeviceFilterState::default()
    });
    let text = render_text(&app, 100, 30);
    assert!(text.contains("Select a device to inspect it."), "{text}");
    assert!(!text.contains("Integrated Camera"), "{text}");
    press(&mut app, KeyCode::Char('i'));
    app.set_search_query("camera".to_owned());
    let empty = render_text(&app, 100, 30);
    assert!(
        empty.contains("No devices match the current search and filter."),
        "{empty}"
    );
}

#[test]
fn filter_modal_footer_fits_minimum_terminal_width() {
    let mut app = App::new();
    app.replace_state(placement_state());
    press(&mut app, KeyCode::Char('f'));
    let text = render_text(&app, 60, 16);
    assert!(text.contains("Esc cancel"), "{text}");
    assert!(text.contains("c clears all"), "{text}");
}

#[test]
fn tree_id_sort_uses_numeric_order_for_multi_digit_ids() {
    let mut state = ReadOnlyState::new(ConnectionGeneration::new(1));
    state.set_connected(ConnectionGeneration::new(1));
    state.replace_devices(vec![
        RawDevice {
            id: DeviceId::new(10),
            rule: "allow id 1111:0001 name \"Ten\" via-port \"1-3\"".to_owned(),
            metadata: None,
        },
        RawDevice {
            id: DeviceId::new(2),
            rule: "allow id 1111:0002 name \"Two\" via-port \"1-2\"".to_owned(),
            metadata: None,
        },
    ]);
    let mut app = App::new();
    app.replace_state(state);
    app.set_device_filter(DeviceFilterState {
        sort: DeviceSort::Id,
        ..DeviceFilterState::default()
    });
    let rows = topology::tree_rows(&app);
    let ids: Vec<u32> = rows
        .iter()
        .filter_map(|row| row.node.device_id.map(DeviceId::get))
        .collect();
    assert_eq!(ids, vec![2, 10]);
}

#[test]
fn search_editing_renders_inline_bar_with_live_results() {
    let mut app = App::new();
    app.replace_state(placement_state());
    press(&mut app, KeyCode::Char('/'));
    for character in "camera".chars() {
        press(&mut app, KeyCode::Char(character));
    }
    let text = render_text(&app, 110, 35);
    assert!(text.contains("Place"), "{text}");
    assert!(text.contains("Devices (1/5)"), "{text}");
    assert!(text.contains("Integrated"), "{text}");
    assert!(text.contains("/ camera_"), "{text}");
    assert!(text.contains("1/5 devices"), "{text}");
    assert!(text.contains("Enter apply | Esc cancel"), "{text}");
    press(&mut app, KeyCode::Char('x'));
    let no_match = render_text(&app, 110, 35);
    assert!(no_match.contains("/ camerax_"), "{no_match}");
    assert!(no_match.contains("0/5 devices"), "{no_match}");
    assert!(no_match.contains("No devices match search"), "{no_match}");
    press(&mut app, KeyCode::Esc);
    assert!(app.search_query().is_empty());
    assert!(app.modal().is_none());
}

#[test]
fn footer_is_limited_to_status_and_help_hint() {
    let mut app = App::new();
    app.replace_state(ready_state());
    let text = render_text(&app, 90, 24);
    assert!(text.contains("? Help"), "{text}");
    assert!(
        text.contains("Ready. Operation idle | Data fresh"),
        "{text}"
    );
    assert!(!text.contains("q quit | r refresh"), "{text}");
    assert!(!text.contains("a/b allow/block"), "{text}");
    assert!(!text.contains("Inspector: i/Esc back"), "{text}");
}

#[test]
fn pending_operation_modal_renders_wait_and_quit_anyway() {
    let state = ready_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    press(&mut app, KeyCode::Char('a'));
    app.apply_offer(Ok(device_offer_for(
        &state,
        DeviceId::new(1),
        DeviceAction::Allow,
    )));
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Enter);
    assert!(app.operation_pending());
    press(&mut app, KeyCode::Char('q'));
    let text = render_text(&app, 100, 30);
    assert!(text.contains("Pending operation"), "{text}");
    assert!(text.contains("cannot revert"), "{text}");
    assert!(text.contains("Wait"), "{text}");
    assert!(text.contains("Quit anyway"), "{text}");
    press(&mut app, KeyCode::Esc);
    assert!(app.modal().is_none());
    assert!(app.operation_pending());
}

#[test]
fn help_modal_sections_align_keys_and_clamp_scroll() {
    let mut app = App::new();
    app.replace_state(ready_state());
    press(&mut app, KeyCode::Char('?'));
    let text = render_text(&app, 80, 24);
    assert_eq!(app.viewport(), (80, 24));
    assert!(text.contains("Keyboard help"), "{text}");
    for section in ["General", "Devices"] {
        assert!(text.contains(section), "missing {section}: {text}");
    }
    assert!(text.contains("Toggle tree / list"), "{text}");
    let row = text
        .lines()
        .find(|line| line.contains("Toggle tree / list"))
        .expect("aligned help row");
    assert!(row.contains("  t"), "{row}");

    for _ in 0..100 {
        press(&mut app, KeyCode::PageDown);
    }
    let max = crate::ui::views::help::max_scroll(80, 24, app.theme());
    assert!(matches!(
        app.modal(),
        Some(crate::ui::modal::Modal::Help(modal)) if modal.scroll == max
    ));
    let bottom = render_text(&app, 80, 24);
    assert!(bottom.contains("Safety notes"), "{bottom}");
    assert!(
        bottom.contains("Permanent device actions are disabled"),
        "{bottom}"
    );
    press(&mut app, KeyCode::PageUp);
    assert!(matches!(
        app.modal(),
        Some(crate::ui::modal::Modal::Help(modal)) if modal.scroll < max
    ));

    let resized = render_text(&app, 60, 16);
    assert!(resized.contains("Keyboard help"), "{resized}");
    let narrow_max = crate::ui::views::help::max_scroll(60, 16, app.theme());
    press(&mut app, KeyCode::PageDown);
    assert!(matches!(
        app.modal(),
        Some(crate::ui::modal::Modal::Help(modal)) if modal.scroll <= narrow_max
    ));
}

#[test]
fn compact_mode_adapts_devices_columns_and_keeps_keys_active() {
    let mut app = App::new();
    app.replace_state(placement_state());
    let medium = render_text(&app, 50, 12);
    assert!(!medium.contains("Terminal too small"), "{medium}");
    assert!(medium.contains("Devices"), "{medium}");
    assert!(medium.contains("Reject"), "{medium}");
    assert!(!medium.contains("VID:PID"), "{medium}");
    let narrow = render_text(&app, 40, 10);
    assert!(narrow.contains("? Help"), "{narrow}");
    assert!(narrow.contains("Place"), "{narrow}");
    assert!(narrow.contains("Status"), "{narrow}");
    assert!(narrow.contains("Device"), "{narrow}");
    assert!(!narrow.contains("Reject"), "{narrow}");
    assert!(!narrow.contains("VID:PID"), "{narrow}");

    press(&mut app, KeyCode::Char('?'));
    let help = render_text(&app, 40, 10);
    assert!(help.contains("Keyboard help"), "{help}");
    assert!(help.contains("General"), "{help}");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('i'));
    let inspector = render_text(&app, 40, 10);
    assert!(inspector.contains("Inspector"), "{inspector}");
}

#[test]
fn compact_events_and_rules_hide_low_priority_columns() {
    let mut state = ready_state();
    state.record_event(BackendEvent::DevicePolicyChanged {
        id: DeviceId::new(1),
        target_old: AuthorizationTarget::Allow,
        target_new: AuthorizationTarget::Block,
        device_rule: "block id 1d6b:0002".to_owned(),
        rule_id: RuleId::new(3),
        attributes: BTreeMap::new(),
    });
    let mut app = App::new();
    app.replace_state(state);
    press(&mut app, KeyCode::Char('2'));
    let events = render_text(&app, 45, 12);
    assert!(events.contains("Kind"), "{events}");
    assert!(events.contains("Device"), "{events}");
    assert!(events.contains("Target"), "{events}");
    assert!(!events.contains("Detail"), "{events}");
    press(&mut app, KeyCode::Char('3'));
    let rules = render_text(&app, 45, 12);
    assert!(rules.contains("ID"), "{rules}");
    assert!(rules.contains("Target"), "{rules}");
    assert!(rules.contains("Rule"), "{rules}");
    assert!(!rules.contains("Persistence"), "{rules}");
}

#[test]
fn compact_device_filter_keeps_selected_row_visible() {
    let mut app = App::new();
    app.replace_state(placement_state());
    press(&mut app, KeyCode::Char('f'));
    let top = render_text(&app, 40, 10);
    assert!(top.contains("Filter Devices"), "{top}");
    assert!(top.contains("Placement"), "{top}");
    assert!(top.contains("Enter apply"), "{top}");
    for _ in 0..6 {
        press(&mut app, KeyCode::Down);
    }
    let bottom = render_text(&app, 40, 10);
    assert!(bottom.contains("Columns"), "{bottom}");
}

#[test]
fn resize_reflow_clamps_help_and_preserves_open_modal() {
    let mut app = App::new();
    app.replace_state(ready_state());
    press(&mut app, KeyCode::Char('?'));
    let _ = render_text(&app, 50, 12);
    for _ in 0..100 {
        press(&mut app, KeyCode::PageDown);
    }
    let narrow_scroll = match app.modal() {
        Some(crate::ui::modal::Modal::Help(modal)) => modal.scroll,
        _ => panic!("help modal"),
    };
    assert!(narrow_scroll > 0);
    app.on_resize(120, 40);
    let max = crate::ui::views::help::max_scroll(120, 40, app.theme());
    assert!(matches!(
        app.modal(),
        Some(crate::ui::modal::Modal::Help(modal)) if modal.scroll <= max
    ));
    let resized = render_text(&app, 120, 40);
    assert!(resized.contains("Keyboard help"), "{resized}");

    press(&mut app, KeyCode::Esc);
    let state = placement_state();
    app.replace_state(state.clone());
    app.apply_offer(Ok(device_offer_for(
        &state,
        DeviceId::new(1),
        DeviceAction::Allow,
    )));
    app.on_resize(40, 10);
    let compact_offer = render_text(&app, 40, 10);
    assert!(compact_offer.contains("Confirm"), "{compact_offer}");
    assert!(matches!(
        app.modal(),
        Some(crate::ui::modal::Modal::Offer(_))
    ));
}
