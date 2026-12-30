use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState};

use crate::domain::device::{AuthorizationTarget, DeviceRecord};
use crate::domain::identity::DeviceId;
use crate::domain::topology::TopologyOrigin;
use crate::ui::app::{App, DeviceView};
use crate::ui::text::sanitize;
use crate::ui::views::topology::{self, TopologyLayout};
use crate::ui::views::{device_details, panel, reject_note, status_text};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    match choose_layout(area, app.show_inspector()) {
        DevicesLayout::FullInspector => render_inspector(frame, app, area),
        DevicesLayout::SplitHorizontal => {
            let chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(62), Constraint::Percentage(38)])
                .split(area);
            render_table(frame, app, chunks[0]);
            render_inspector(frame, app, chunks[1]);
        }
        DevicesLayout::SplitVertical => {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
                .split(area);
            render_table(frame, app, chunks[0]);
            render_inspector(frame, app, chunks[1]);
        }
        DevicesLayout::TableOnly => render_table(frame, app, area),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevicesLayout {
    FullInspector,
    SplitHorizontal,
    SplitVertical,
    TableOnly,
}

pub fn choose_layout(area: Rect, show_inspector: bool) -> DevicesLayout {
    if show_inspector {
        DevicesLayout::FullInspector
    } else if area.height > area.width && area.height >= 24 {
        DevicesLayout::SplitVertical
    } else if area.width >= 100 {
        DevicesLayout::SplitHorizontal
    } else {
        DevicesLayout::TableOnly
    }
}

struct DeviceRow {
    placement: String,
    placement_style: Style,
    id: String,
    target: Option<AuthorizationTarget>,
    vid_pid: String,
    device: String,
    tag: String,
    device_style: Style,
    port: String,
    reject: String,
    context: bool,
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
    let search_suffix = if app.search_active() {
        format!(" | search \"{}\"", sanitize(app.search_query(), 32))
    } else {
        String::new()
    };
    let filter_suffix = app
        .device_filter_summary()
        .map(|summary| format!(" | {summary}"))
        .unwrap_or_default();
    let count = if app.device_filtering_active() {
        format!("{}/{}", app.visible_devices().len(), state.device_count())
    } else {
        state.device_count().to_string()
    };
    let title = if area.width < 60 {
        format!(" Devices ({count}) | {mode}{search_suffix}{filter_suffix} ")
    } else {
        format!(" Devices ({count}) | {mode}{search_suffix}{filter_suffix} | Enter/i details ")
    };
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
            let visible = app.visible_devices();
            if app.device_filtering_active() && visible.is_empty() {
                frame.render_widget(
                    Paragraph::new(empty_devices_message(app)).block(panel(title)),
                    area,
                );
                return;
            }
            let rows = visible
                .into_iter()
                .map(|device| flat_row(app, device))
                .collect::<Vec<_>>();
            (rows, app.selected_visible_device_index().or(Some(0)))
        }
        DeviceView::Tree => {
            let layout = tree_layout.unwrap_or(TopologyLayout::Tree);
            let entries = topology::tree_rows(app);
            if app.device_filtering_active() && entries.is_empty() {
                frame.render_widget(
                    Paragraph::new(empty_devices_message(app)).block(panel(title)),
                    area,
                );
                return;
            }
            let rows = entries
                .into_iter()
                .map(|entry| tree_row(app, &entry, layout))
                .collect::<Vec<_>>();
            (rows, app.topology_selected_index())
        }
    };
    let columns = app.device_columns(area.width);
    let rows = rows.into_iter().map(|row| table_row(app, row, columns));
    let mut headers = vec!["Place"];
    if columns.show_id {
        headers.push("ID");
    }
    if columns.show_status {
        headers.push("Status");
    }
    headers.push("Device");
    if columns.show_vid {
        headers.push("VID:PID");
    }
    if columns.show_port {
        headers.push("Port");
    }
    if columns.show_reject {
        headers.push("Reject");
    }
    let header = Row::new(headers).style(app.theme().heading());
    let mut constraints = vec![Constraint::Length(5)];
    if columns.show_id {
        constraints.push(Constraint::Length(4));
    }
    if columns.show_status {
        constraints.push(Constraint::Length(8));
    }
    constraints.push(Constraint::Min(13));
    if columns.show_vid {
        constraints.push(Constraint::Length(9));
    }
    if columns.show_port {
        constraints.push(Constraint::Length(6));
    }
    if columns.show_reject {
        constraints.push(Constraint::Length(9));
    }
    let table = Table::new(rows, constraints)
        .header(header)
        .block(panel(title))
        .column_spacing(1)
        .highlight_symbol("> ")
        .row_highlight_style(app.theme().selection());
    let mut state = TableState::new().with_selected(selected);
    frame.render_stateful_widget(table, area, &mut state);
}

fn table_row(app: &App, row: DeviceRow, columns: crate::ui::filter::DeviceColumns) -> Row<'static> {
    let muted = app.theme().muted();
    let context = row.context;
    let (status, status_style) = match row.target {
        Some(_) => (
            status_text(row.target),
            if context {
                muted
            } else {
                app.theme().target(row.target)
            },
        ),
        None => ("-".to_owned(), muted),
    };
    let placement_style = if context { muted } else { row.placement_style };
    let device_style = if context { muted } else { row.device_style };
    let device_cell = if row.tag.is_empty() {
        Cell::from(row.device).style(device_style)
    } else {
        let spans = vec![
            Span::styled(row.device, device_style),
            Span::styled(row.tag, muted),
        ];
        Cell::from(Text::from(Line::from(spans)))
    };
    let mut cells = vec![Cell::from(row.placement).style(placement_style)];
    if columns.show_id {
        cells.push(Cell::from(row.id).style(if context { muted } else { app.theme().base() }));
    }
    if columns.show_status {
        cells.push(Cell::from(status).style(status_style));
    }
    cells.push(device_cell);
    if columns.show_vid {
        cells.push(Cell::from(row.vid_pid).style(if context { muted } else { app.theme().base() }));
    }
    if columns.show_port {
        cells.push(Cell::from(row.port).style(if context { muted } else { app.theme().base() }));
    }
    if columns.show_reject {
        cells.push(Cell::from(row.reject).style(if context { muted } else { app.theme().base() }));
    }
    Row::new(cells)
}

fn flat_row(app: &App, device: &DeviceRecord) -> DeviceRow {
    let device_style = animation_style(app, Some(device.id)).unwrap_or_else(|| app.theme().base());
    let placement = app.placement_for_device(device);
    DeviceRow {
        placement: placement.column_symbol().to_owned(),
        placement_style: app.theme().placement(placement.exposure),
        id: device.id.to_string(),
        target: device.target,
        vid_pid: device
            .fingerprint
            .vid_pid
            .as_deref()
            .map(|value| sanitize(value, 12))
            .unwrap_or_else(|| "?".to_owned()),
        device: sanitize(&device.display_name(), 48),
        tag: String::new(),
        device_style,
        port: device
            .fingerprint
            .via_port
            .as_deref()
            .map(|value| sanitize(value, 12))
            .unwrap_or_else(|| "?".to_owned()),
        reject: reject_note(app.state(), device.id).to_owned(),
        context: false,
    }
}

fn tree_row(app: &App, entry: &topology::TreeRow<'_>, layout: TopologyLayout) -> DeviceRow {
    let node = entry.node;
    let label = sanitize(&node.label, 48);
    let node_tag = topology::node_tag(node.kind);
    let device_style = if entry.context || node.origin == TopologyOrigin::Placeholder {
        app.theme().muted()
    } else {
        animation_style(app, node.device_id).unwrap_or_else(|| app.theme().base())
    };
    let device = match layout {
        TopologyLayout::Tree => format!("{}{label}", entry.prefix),
        TopologyLayout::PathTable => {
            let fold = topology::fold_marker(entry.has_children, entry.expanded);
            if node.path.starts_with('~') {
                format!("{fold}{label}")
            } else {
                format!("{fold}{} {label}", sanitize(&node.path, 40))
            }
        }
    };
    let placement = node
        .device_id
        .and_then(|id| app.state().device(id))
        .map(|device| app.placement_for_device(device));
    DeviceRow {
        placement: placement
            .as_ref()
            .map(|value| value.column_symbol().to_owned())
            .unwrap_or_else(|| "-".to_owned()),
        placement_style: placement
            .as_ref()
            .map(|value| app.theme().placement(value.exposure))
            .unwrap_or_else(|| app.theme().muted()),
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
        tag: node_tag.to_owned(),
        device_style,
        port: if node.path.starts_with('~') {
            "-".to_owned()
        } else {
            sanitize(&node.path, 12)
        },
        reject: node
            .device_id
            .map(|id| reject_note(app.state(), id).to_owned())
            .unwrap_or_else(|| "-".to_owned()),
        context: entry.context,
    }
}

fn animation_style(app: &App, device_id: Option<DeviceId>) -> Option<Style> {
    let frame = device_id.and_then(|id| app.device_animation_frame(id))?;
    let style = if frame % 2 == 0 {
        app.theme().accent()
    } else {
        app.theme().muted()
    };
    Some(style.add_modifier(Modifier::BOLD))
}

fn empty_devices_message(app: &App) -> String {
    if app.search_active() && app.device_filters_active() {
        "No devices match the current search and filter.".to_owned()
    } else if app.search_active() {
        format!(
            "No devices match search \"{}\".",
            sanitize(app.search_query(), 40)
        )
    } else {
        "No devices match the active filter.".to_owned()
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
        let visible = app.visible_devices();
        let device = app
            .selected_visible_device_index()
            .and_then(|index| visible.get(index).copied());
        let node = device.and_then(|device| app.topology().node_for_device(device.id));
        (device, node)
    };
    device_details::render(frame, app, area, device, node);
}
