use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::Color;
use std::collections::BTreeMap;

use crate::domain::action_guard::DeviceAction;
use crate::domain::backend::{BackendEvent, RawDevice, RawRule};
use crate::domain::device::AuthorizationTarget;
use crate::domain::identity::{ConnectionGeneration, DeviceId, RuleId};
use crate::domain::metadata::{DeviceMetadata, MetadataSource};
use crate::domain::state::ReadOnlyState;
use crate::ui::app::{App, DeviceView};
use crate::ui::render;
use crate::ui::test_support::{
    deep_topology_state, device_offer_for, placement_state, ready_state, topology_state,
};
use crate::ui::theme::{ColorMode, Theme};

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

fn cell_colors(app: &App, width: u16, height: u16) -> Vec<(Color, Color)> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| render(frame, app)).unwrap();
    let buffer = terminal.backend().buffer();
    let mut colors = Vec::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            if let Some(cell) = buffer.cell((x, y)) {
                colors.push((cell.fg, cell.bg));
            }
        }
    }
    colors
}

fn color_at(app: &App, width: u16, height: u16, needle: &str) -> Color {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| render(frame, app)).unwrap();
    let buffer = terminal.backend().buffer();
    for y in 0..buffer.area.height {
        let row: String = (0..buffer.area.width)
            .map(|x| buffer.cell((x, y)).map(|cell| cell.symbol()).unwrap_or(" "))
            .collect();
        if let Some(byte_index) = row.find(needle) {
            let x = row[..byte_index].chars().count() as u16;
            return buffer
                .cell((x, y))
                .map(|cell| cell.fg)
                .unwrap_or(Color::Reset);
        }
    }
    panic!("text {needle:?} not found in rendered frame");
}

fn color_in_line(app: &App, width: u16, height: u16, line_needle: &str, needle: &str) -> Color {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| render(frame, app)).unwrap();
    let buffer = terminal.backend().buffer();
    for y in 0..buffer.area.height {
        let row: String = (0..buffer.area.width)
            .map(|x| buffer.cell((x, y)).map(|cell| cell.symbol()).unwrap_or(" "))
            .collect();
        if row.contains(line_needle) {
            let byte_index = row.find(needle).expect("needle in line");
            let x = row[..byte_index].chars().count() as u16;
            return buffer
                .cell((x, y))
                .map(|cell| cell.fg)
                .unwrap_or(Color::Reset);
        }
    }
    panic!("line {line_needle:?} not found in rendered frame");
}

fn topology_app_with_selection(downs: usize) -> App {
    let mut app = App::new();
    app.replace_state(topology_state());
    for _ in 0..downs {
        press(&mut app, KeyCode::Down);
    }
    app
}

#[test]
fn topology_view_shows_tree_metadata_and_masks_identifiers_by_default() {
    let mut app = topology_app_with_selection(4);
    assert_eq!(app.topology_selected_path(), Some("1-2.4"));
    let text = render_text(&app, 160, 62);
    assert!(text.contains("Devices (6) | tree"));
    assert!(text.contains("ID"));
    assert!(text.contains("Status"));
    assert!(text.contains("VID:PID"));
    assert!(text.contains("Reject"));
    assert!(text.contains("├── "), "{text}");
    assert!(text.contains("└── "), "{text}");
    assert!(text.contains("[hub]"), "{text}");
    assert!(!text.contains("■"));
    assert!(!text.contains("▼"));
    assert!(!text.contains("►"));
    assert!(!text.contains("⌂"));
    assert!(!text.contains("♦"));
    assert!(!text.contains("•"));
    assert!(!text.contains("○"));
    assert!(text.contains("│   "), "{text}");
    assert!(text.contains("Synthetic USB Hub"));
    assert!(text.contains("composite device"));
    assert!(text.contains("Synthetic Receiver Vendor"));
    assert!(text.contains("Synthetic USB Receiver"));
    assert!(text.contains("Manufacturer: Synthetic Receiver Vendor"));
    assert!(text.contains("Product: Synthetic USB Receiver"));
    assert!(text.contains("Kernel authorized: yes"));
    assert!(text.contains("Runtime PM"), "{text}");
    assert!(text.contains("2000 ms"));
    assert!(text.contains("HID 03:01:02 (mouse)"));
    assert!(text.contains("driver usbhid"));
    assert!(text.contains("Serial: <masked>"));
    assert!(text.contains("Hash: <masked>"));
    assert!(text.contains("Matching policy rule"));
    assert!(text.contains("not exposed by USBGuard D-Bus"));
    assert!(text.contains("Placement:"));
    assert!(!text.contains("SERIAL-SECRET"));
    press(&mut app, KeyCode::Char('v'));
    let revealed = render_text(&app, 160, 62);
    assert!(revealed.contains("SERIAL-SECRET"));
    assert!(revealed.contains("SENSITIVE VALUES REVEALED"));
    press(&mut app, KeyCode::Char('1'));
    let hidden = render_text(&app, 160, 45);
    assert!(!hidden.contains("SERIAL-SECRET"));
}

#[test]
fn deep_topology_uses_compact_paths_and_small_terminal_details_work() {
    let mut app = App::new();
    app.replace_state(deep_topology_state());
    let wide = render_text(&app, 80, 24);
    assert!(wide.contains("Devices (8) | path"), "{wide}");
    assert!(wide.contains("path"));
    assert!(wide.contains("Deep Keyboard"), "{wide}");
    let small = render_text(&app, 60, 16);
    assert!(small.contains("Devices"));
    assert!(small.contains("path"));
    press(&mut app, KeyCode::Enter);
    let details = render_text(&app, 60, 16);
    assert!(details.contains("Inspector"));
    assert!(details.contains("USBGuard target"));
}

#[test]
fn hub_block_confirmation_warns_about_downstream_devices_and_is_not_recursive() {
    let state = topology_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    press(&mut app, KeyCode::Down);
    app.apply_offer(Ok(device_offer_for(
        &state,
        DeviceId::new(2),
        DeviceAction::Block,
    )));
    let text = render_text(&app, 140, 40);
    assert!(text.contains("Temporary BLOCK on device #2"));
    assert!(text.contains("WARNING: this is a hub"));
    assert!(text.contains("downstream USBGuard device"));
    assert!(text.contains("not recursive"), "{text}");
    assert!(text.contains("Downstream:"));
    assert!(text.contains("#4 Synthetic HID Vendor Synthetic USB Keyboard"));
}

#[test]
fn placeholder_details_explain_no_action_and_keep_downstream_selectable() {
    let mut app = topology_app_with_selection(5);
    assert_eq!(
        app.topology_selected_path(),
        Some(crate::domain::topology::UNPLACED_GROUP_PATH)
    );
    press(&mut app, KeyCode::Enter);
    let text = render_text(&app, 100, 35);
    assert!(text.contains("Topology entry"));
    assert!(text.contains("not a USBGuard device"));
    assert!(text.contains("no allow/block action"));
    assert!(text.contains("Downstream devices remain individually selectable"));
}

#[test]
fn devices_tree_is_default_and_t_toggles_to_list_and_back() {
    let mut app = App::new();
    app.replace_state(topology_state());
    assert_eq!(app.device_view(), DeviceView::Tree);
    let tree = render_text(&app, 120, 30);
    assert!(tree.contains("Devices (6) | tree"));
    assert!(tree.contains("├── "));
    assert!(tree.contains("└── "));
    assert!(tree.contains("ID"));
    assert!(tree.contains("Reject"));
    assert!(tree.contains("Synthetic Hub"), "{tree}");
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.device_view(), DeviceView::List);
    let list = render_text(&app, 120, 30);
    assert!(list.contains("Devices (6) | list"));
    assert!(list.contains("ID"));
    assert!(list.contains("Reject"));
    assert!(!list.contains("Devices (6) | tree"));
    assert!(!list.contains("├── "));
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.device_view(), DeviceView::Tree);
    let back = render_text(&app, 120, 30);
    assert!(back.contains("Devices (6) | tree"));
}

#[test]
fn missing_empty_and_unavailable_metadata_are_distinguished_in_details() {
    let mut state = ReadOnlyState::new(ConnectionGeneration::new(1));
    state.set_connected(ConnectionGeneration::new(1));
    state.replace_devices(vec![RawDevice {
        id: DeviceId::new(1),
        rule: "allow id 3333:4444 serial \"\" name \"Receiver\" via-port \"1-2.4\"".to_owned(),
        metadata: Some(DeviceMetadata {
            source: MetadataSource::Sysfs,
            manufacturer: Some(String::new()),
            product: None,
            ..DeviceMetadata::default()
        }),
    }]);
    state.replace_rules(Vec::<RawRule>::new());
    state.set_implicit_policy_target("block");
    let mut app = App::new();
    app.replace_state(state);
    press(&mut app, KeyCode::Char('i'));
    let text = render_text(&app, 120, 40);
    assert!(text.contains("Serial: empty"));
    assert!(text.contains("Manufacturer: empty"));
    assert!(text.contains("Product: unavailable"));
    assert!(text.contains("Interface details unavailable"));
    let mut missing = App::new();
    missing.replace_state(crate::ui::test_support::ready_state());
    press(&mut missing, KeyCode::Char('i'));
    let missing_text = render_text(&missing, 120, 40);
    assert!(missing_text.contains("Manufacturer: unavailable"));
    assert!(missing_text.contains("Metadata source: not available"));
}

#[test]
fn modal_focus_marker_is_visible_without_color_and_arrows_update_it() {
    let state = topology_state();
    let mut app = App::new();
    app.replace_state(state.clone());
    app.apply_offer(Ok(device_offer_for(
        &state,
        DeviceId::new(2),
        DeviceAction::Block,
    )));
    let before = render_text(&app, 100, 40);
    assert!(before.contains("> [ Cancel ]"));
    assert!(before.contains("Confirm"));
    press(&mut app, KeyCode::Right);
    let after = render_text(&app, 100, 40);
    assert!(after.contains("> [ Confirm ]"));
    assert!(after.contains("Left/Right or Tab focus"));
    press(&mut app, KeyCode::Left);
    let again = render_text(&app, 100, 40);
    assert!(again.contains("> [ Cancel ]"));
}

#[test]
fn help_is_scrollable_at_minimum_terminal_size() {
    let mut app = App::new();
    app.replace_state(topology_state());
    press(&mut app, KeyCode::Char('?'));
    let top = render_text(&app, 60, 16);
    assert!(top.contains("Keyboard help"));
    let mut bottom = String::new();
    let mut saw_permanent = false;
    for _ in 0..40 {
        press(&mut app, KeyCode::PageDown);
        bottom = render_text(&app, 60, 16);
        if bottom.contains("Permanent device actions are disabled") {
            saw_permanent = true;
            break;
        }
    }
    assert!(saw_permanent, "{bottom}");
    assert!(bottom.contains("PgUp/PgDn or Up/Down"));
    press(&mut app, KeyCode::Esc);
    assert!(app.modal().is_none());
}

#[test]
fn no_color_and_ansi_themes_use_terminal_defaults_and_never_rgb() {
    let state = topology_state();
    let mut no_color = App::with_theme(Theme::from_mode(ColorMode::None));
    no_color.replace_state(state.clone());
    no_color.apply_offer(Ok(device_offer_for(
        &state,
        DeviceId::new(2),
        DeviceAction::Block,
    )));
    let text = render_text(&no_color, 100, 40);
    assert!(text.contains("> [ Cancel ]"));
    assert!(text.contains("WARNING: this is a hub"));
    let no_color_styles = cell_colors(&no_color, 100, 40);
    assert!(
        no_color_styles
            .iter()
            .all(|(fg, bg)| *fg == Color::Reset && *bg == Color::Reset),
        "NO_COLOR theme leaked a foreground/background color"
    );
    let mut ansi = App::with_theme(Theme::from_mode(ColorMode::Ansi16));
    ansi.replace_state(state.clone());
    ansi.apply_offer(Ok(device_offer_for(
        &state,
        DeviceId::new(2),
        DeviceAction::Block,
    )));
    let styles = cell_colors(&ansi, 100, 40);
    assert!(
        styles.iter().all(
            |(fg, bg)| !matches!(fg, Color::Rgb(_, _, _) | Color::Indexed(_))
                && !matches!(bg, Color::Rgb(_, _, _) | Color::Indexed(_))
        ),
        "ANSI16 theme emitted indexed/RGB colors"
    );
}

#[test]
fn semantic_colors_apply_to_details_events_rules_and_diagnostics() {
    let mut app = App::with_theme(Theme::from_mode(ColorMode::Ansi16));
    app.replace_state(ready_state());
    press(&mut app, KeyCode::Char('i'));
    let details = render_text(&app, 120, 50);
    assert!(details.contains("USBGuard target"));
    assert_eq!(color_at(&app, 120, 50, "USBGuard target"), Color::Cyan);
    assert_eq!(color_at(&app, 120, 50, "allow —"), Color::Green);
    assert_eq!(color_at(&app, 120, 50, "Source:"), Color::Cyan);

    let mut event_state = ready_state();
    event_state.record_event(BackendEvent::DevicePolicyChanged {
        id: DeviceId::new(1),
        target_old: AuthorizationTarget::Allow,
        target_new: AuthorizationTarget::Block,
        device_rule: "block id 1d6b:0002".to_owned(),
        rule_id: RuleId::new(3),
        attributes: BTreeMap::new(),
    });
    let mut events_app = App::with_theme(Theme::from_mode(ColorMode::Ansi16));
    events_app.replace_state(event_state);
    press(&mut events_app, KeyCode::Char('2'));
    let events = render_text(&events_app, 120, 30);
    assert!(events.contains("policy-changed"));
    assert_eq!(
        color_at(&events_app, 120, 30, "policy-changed"),
        Color::Cyan
    );
    assert_eq!(color_at(&events_app, 120, 30, "allow ->"), Color::Green);
    assert_eq!(color_at(&events_app, 120, 30, "block"), Color::Red);

    let mut rules_app = App::with_theme(Theme::from_mode(ColorMode::Ansi16));
    rules_app.replace_state(ready_state());
    press(&mut rules_app, KeyCode::Char('3'));
    let rules = render_text(&rules_app, 120, 30);
    assert!(rules.contains("reject"));
    assert_eq!(color_at(&rules_app, 120, 30, "reject"), Color::Red);

    let mut diagnostics_app = App::with_theme(Theme::from_mode(ColorMode::Ansi16));
    diagnostics_app.replace_state(placement_state());
    press(&mut diagnostics_app, KeyCode::Char('4'));
    let diagnostics = render_text(&diagnostics_app, 140, 70);
    assert!(diagnostics.contains("Connection: connected"));
    assert_eq!(
        color_at(&diagnostics_app, 140, 70, "Connection:"),
        Color::Cyan
    );
    assert_eq!(
        color_in_line(
            &diagnostics_app,
            140,
            70,
            "Connection: connected",
            "connected"
        ),
        Color::Green
    );
    assert_eq!(
        color_at(&diagnostics_app, 140, 70, "Devices fresh:"),
        Color::Cyan
    );
    assert_eq!(
        color_in_line(&diagnostics_app, 140, 70, "Devices fresh: yes", "yes"),
        Color::Green
    );
}

#[test]
fn diagnostics_explains_polkit_agent_requirements_without_claiming_agent_state() {
    let mut app = App::new();
    app.replace_state(topology_state());
    press(&mut app, KeyCode::Char('4'));
    let text = render_text(&app, 120, 45);
    assert!(text.contains("Polkit via D-Bus; auto agent default"));
    assert!(text.contains("Session display"));
    assert!(text.contains("Session transport"));
    assert!(text.contains("pkttyagent"));
    assert!(text.contains("Polkit guidance"));
    assert!(text.contains("no pkexec or sudo"));
}
