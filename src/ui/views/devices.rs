use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState};

use crate::domain::device::{AuthorizationTarget, DeviceRecord};
use crate::ui::app::{App, DeviceView};
use crate::ui::text::sanitize;
use crate::ui::views::topology::{self, TopologyLayout};
use crate::ui::views::{device_details, panel, reject_note, status_text};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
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

struct DeviceRow {
    id: String,
    target: Option<AuthorizationTarget>,
    vid_pid: String,
    device: String,
    port: String,
    reject: String,
}

fn render_table(frame: &mut Frame, app: &App, area: Rect) {
    let state = app.state();
    let tree_layout = (app.device_view() == DeviceView::Tree)
        .then(|| topology::choose_layout(app.topology().max_depth(), area.width));
    let mode = match app.device_view() {
        DeviceView::List => "list",
        DeviceView::Tree => match tree_layout {
            Some(TopologyLayout::PathTable) => "path",
            _ => "tree",
        },
    };
    let title = format!(
        " Devices ({}) | {mode} | Enter/i details ",
        state.device_count(),
    );
    if state.device_count() == 0 {
        let message = if state.devices_are_fresh() {
            "No USB devices reported by USBGuard. Press r to refresh; ? for help."
        } else {
            "No fresh device data: waiting for D-Bus or permission. Press r to retry; ? for help."
        };
        frame.render_widget(Paragraph::new(message).block(panel(title)), area);
        return;
    }

    let (rows, selected) = match app.device_view() {
        DeviceView::List => {
            let rows = state
                .devices()
                .map(|device| flat_row(app, device))
                .collect::<Vec<_>>();
            (rows, Some(app.selected_device()))
        }
        DeviceView::Tree => {
            let layout = tree_layout.unwrap_or(TopologyLayout::Tree);
            let rows = topology::tree_rows(app)
                .into_iter()
                .map(|entry| tree_row(app, &entry, layout))
                .collect::<Vec<_>>();
            (rows, app.topology_selected_index())
        }
    };
    let rows = rows.into_iter().map(|row| table_row(app, row));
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
    let mut state = TableState::new().with_selected(selected);
    frame.render_stateful_widget(table, area, &mut state);
}

fn table_row(app: &App, row: DeviceRow) -> Row<'static> {
    let (status, style) = match row.target {
        Some(_) => (status_text(row.target), app.theme().target(row.target)),
        None => ("-".to_owned(), app.theme().muted()),
    };
    Row::new(vec![
        Cell::from(row.id),
        Cell::from(status).style(style),
        Cell::from(row.vid_pid),
        Cell::from(row.device),
        Cell::from(row.port),
        Cell::from(row.reject),
    ])
}

fn flat_row(app: &App, device: &DeviceRecord) -> DeviceRow {
    DeviceRow {
        id: device.id.to_string(),
        target: device.target,
        vid_pid: device
            .fingerprint
            .vid_pid
            .as_deref()
            .map(|value| sanitize(value, 12))
            .unwrap_or_else(|| "?".to_owned()),
        device: sanitize(&device.display_name(), 48),
        port: device
            .fingerprint
            .via_port
            .as_deref()
            .map(|value| sanitize(value, 12))
            .unwrap_or_else(|| "?".to_owned()),
        reject: reject_note(app.state(), device.id).to_owned(),
    }
}

fn tree_row(app: &App, entry: &topology::TreeRow<'_>, layout: TopologyLayout) -> DeviceRow {
    let node = entry.node;
    let label = sanitize(&node.label, 48);
    let device = match layout {
        TopologyLayout::Tree => format!("{}{}", entry.prefix, label),
        TopologyLayout::PathTable => {
            let marker = if entry.has_children {
                if entry.expanded { "▾ " } else { "▸ " }
            } else {
                ""
            };
            if node.path.starts_with('~') {
                format!("{marker}{label}")
            } else {
                format!("{marker}{} {label}", sanitize(&node.path, 40))
            }
        }
    };
    DeviceRow {
        id: node
            .device_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "-".to_owned()),
        target: node.target,
        vid_pid: node
            .vid_pid
            .as_deref()
            .map(|value| sanitize(value, 12))
            .unwrap_or_else(|| "?".to_owned()),
        device,
        port: if node.path.starts_with('~') {
            "-".to_owned()
        } else {
            sanitize(&node.path, 12)
        },
        reject: node
            .device_id
            .map(|id| reject_note(app.state(), id).to_owned())
            .unwrap_or_else(|| "-".to_owned()),
    }
}

fn render_inspector(frame: &mut Frame, app: &App, area: Rect) {
    let (device, node) = if app.device_view() == DeviceView::Tree {
        let node = app.topology_selected_node();
        let device = node
            .and_then(|node| node.device_id)
            .and_then(|id| app.state().device(id));
        (device, node)
    } else {
        let device = app.state().devices().nth(app.selected_device());
        let node = device.and_then(|device| app.topology().node_for_device(device.id));
        (device, node)
    };
    device_details::render(frame, app, area, device, node);
}
