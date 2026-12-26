use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState, Wrap};

use crate::domain::DeviceRecord;
use crate::ui::app::App;
use crate::ui::text::sanitize;
use crate::ui::views::{panel, reject_note, target_text};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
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
    let title = format!(" Devices ({}) ", devices.len());
    if devices.is_empty() {
        let message = if state.devices_are_fresh() {
            "No USB devices reported by USBGuard."
        } else {
            "No fresh device data: waiting for D-Bus or permission."
        };
        frame.render_widget(Paragraph::new(message).block(panel(title)), area);
        return;
    }

    let rows = devices.iter().map(|device| {
        let name = device
            .fingerprint
            .name
            .as_deref()
            .map(|name| sanitize(name, 40))
            .unwrap_or_else(|| "(no name)".to_owned());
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
            Cell::from(target_text(device.target)),
            Cell::from(vid_pid),
            Cell::from(name),
            Cell::from(port),
            Cell::from(reject_note(state, device.id)),
        ])
    });
    let header = Row::new(vec![
        "ID",
        "Target",
        "VID:PID",
        "Name",
        "Port",
        "Reject check",
    ])
    .style(Style::default().add_modifier(Modifier::BOLD));
    let table = Table::new(
        rows,
        [
            Constraint::Length(5),
            Constraint::Length(6),
            Constraint::Length(9),
            Constraint::Min(14),
            Constraint::Length(7),
            Constraint::Length(12),
        ],
    )
    .header(header)
    .block(panel(title))
    .column_spacing(1)
    .highlight_symbol("▶ ")
    .row_highlight_style(Style::default().fg(Color::Black).bg(Color::Cyan));
    let mut state = TableState::new().with_selected(Some(app.selected_device()));
    frame.render_stateful_widget(table, area, &mut state);
}

fn render_inspector(frame: &mut Frame, app: &App, area: Rect) {
    let state = app.state();
    let device = state.devices().nth(app.selected_device());
    let Some(device) = device else {
        frame.render_widget(
            Paragraph::new("Select a device to inspect it.")
                .block(panel(" Inspector (read-only) ")),
            area,
        );
        return;
    };
    let fingerprint = &device.fingerprint;
    let lines = vec![
        field("Session ID", device.id.to_string()),
        field("Target", target_text(device.target).to_owned()),
        field(
            "VID:PID",
            fingerprint
                .vid_pid
                .as_deref()
                .map(|value| sanitize(value, 64))
                .unwrap_or_else(|| "not provided".to_owned()),
        ),
        field(
            "Name",
            fingerprint
                .name
                .as_deref()
                .map(|value| sanitize(value, 120))
                .unwrap_or_else(|| "not provided".to_owned()),
        ),
        field(
            "Port",
            fingerprint
                .via_port
                .as_deref()
                .map(|value| sanitize(value, 64))
                .unwrap_or_else(|| "not provided".to_owned()),
        ),
        field(
            "Connect type",
            fingerprint
                .connect_type
                .as_deref()
                .map(|value| sanitize(value, 64))
                .unwrap_or_else(|| "not provided".to_owned()),
        ),
        field("Serial", "hidden by default".to_owned()),
        field(
            "Hash",
            if fingerprint.hash.is_some() {
                "present (masked)".to_owned()
            } else {
                "not provided".to_owned()
            },
        ),
        field("Reject check", reject_note(state, device.id).to_owned()),
    ];
    let mut text = vec![Line::from("Source: USBGuard D-Bus device rule.")];
    text.extend(lines);
    if let Some(error) = &device.parse_error {
        text.push(Line::from(Span::styled(
            format!("Parse issue: {}", sanitize(error, 120)),
            Style::default().fg(Color::Yellow),
        )));
    }
    text.push(Line::from(
        "Session ID is not a persistent identity; serial/hash are not shown by default.",
    ));
    frame.render_widget(
        Paragraph::new(text)
            .wrap(Wrap { trim: true })
            .block(panel(" Inspector (read-only) ")),
        area,
    );
}

fn field<'a>(label: &'a str, value: String) -> Line<'a> {
    Line::from(vec![
        Span::styled(format!("{label}: "), Style::default().fg(Color::DarkGray)),
        Span::raw(value),
    ])
}
