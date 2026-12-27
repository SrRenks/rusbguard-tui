use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState};

use crate::domain::DeviceRecord;
use crate::ui::app::{App, DeviceView};
use crate::ui::text::sanitize;
use crate::ui::views::{device_details, panel, reject_note, status_text};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    if app.device_view() == DeviceView::Tree {
        crate::ui::views::topology::render(frame, app, area);
        return;
    }
    if app.show_inspector() {
        render_inspector(frame, app, area);
        return;
    }
    if area.width >= 100 {
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(62), Constraint::Percentage(38)])
            .split(area);
        render_table(frame, app, chunks[0]);
        render_inspector(frame, app, chunks[1]);
    } else {
        render_table(frame, app, area);
    }
}

fn render_table(frame: &mut Frame, app: &App, area: Rect) {
    let state = app.state();
    let devices: Vec<&DeviceRecord> = state.devices().collect();
    let title = format!(
        " Devices ({}) | {} | Enter/i details ",
        devices.len(),
        app.device_view().label()
    );
    if devices.is_empty() {
        let message = if state.devices_are_fresh() {
            "No USB devices reported by USBGuard. Press r to refresh; ? for help."
        } else {
            "No fresh device data: waiting for D-Bus or permission. Press r to retry; ? for help."
        };
        frame.render_widget(Paragraph::new(message).block(panel(title)), area);
        return;
    }

    let rows = devices.iter().map(|device| {
        let name = sanitize(&device.display_name(), 48);
        let vid_pid = device
            .fingerprint
            .vid_pid
            .as_deref()
            .map(|value| sanitize(value, 12))
            .unwrap_or_else(|| "?".to_owned());
        let port = device
            .fingerprint
            .via_port
            .as_deref()
            .map(|value| sanitize(value, 12))
            .unwrap_or_else(|| "?".to_owned());
        Row::new(vec![
            Cell::from(device.id.to_string()),
            Cell::from(status_text(device.target)).style(app.theme().target(device.target)),
            Cell::from(vid_pid),
            Cell::from(name),
            Cell::from(port),
            Cell::from(reject_note(state, device.id)),
        ])
    });
    let header = Row::new(vec!["ID", "Status", "VID:PID", "Device", "Port", "Reject"])
        .style(app.theme().heading());
    let table = Table::new(
        rows,
        [
            Constraint::Length(4),
            Constraint::Length(8),
            Constraint::Length(9),
            Constraint::Min(13),
            Constraint::Length(6),
            Constraint::Length(10),
        ],
    )
    .header(header)
    .block(panel(title))
    .column_spacing(1)
    .highlight_symbol("▶ ")
    .row_highlight_style(app.theme().selection());
    let mut state = TableState::new().with_selected(Some(app.selected_device()));
    frame.render_stateful_widget(table, area, &mut state);
}

fn render_inspector(frame: &mut Frame, app: &App, area: Rect) {
    let device = app.state().devices().nth(app.selected_device());
    let node = device.and_then(|device| app.topology().node_for_device(device.id));
    device_details::render(frame, app, area, device, node);
}
