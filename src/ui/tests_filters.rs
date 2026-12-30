use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

use crate::domain::action_guard::DeviceAction;
use crate::domain::identity::DeviceId;
use crate::ui::app::App;
use crate::ui::filter::{
    AttachmentFilter, DeviceFilterState, DeviceSort, PlacementFilter, RejectFilter, SortDirection,
    StatusFilter,
};
use crate::ui::test_support::{candidate_state, device_offer_for, placement_state};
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
