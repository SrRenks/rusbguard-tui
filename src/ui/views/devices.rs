use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState, Wrap};

use crate::domain::DeviceRecord;
use crate::ui::app::App;
use crate::ui::privacy::{MASK, masked_text};
use crate::ui::text::sanitize;
use crate::ui::views::{panel, reject_detail, reject_note, target_text};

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
                .block(panel(" Inspector (i toggle, PgUp/PgDn scroll) ")),
            area,
        );
        return;
    };
    let lines = inspector_lines(app, device);
    let scroll = app
        .inspector_scroll()
        .min(lines.len().saturating_sub(1) as u16);
    let title = if app.reveal_sensitive() {
        " Inspector | SENSITIVE VALUES REVEALED | PgUp/PgDn scroll "
    } else {
        " Inspector (i toggle, PgUp/PgDn scroll) "
    };
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .scroll((scroll, 0))
            .block(panel(title)),
        area,
    );
}

fn inspector_lines(app: &App, device: &DeviceRecord) -> Vec<Line<'static>> {
    let state = app.state();
    let fingerprint = &device.fingerprint;
    let reveal = app.reveal_sensitive();
    let serial = secret_value(fingerprint.serial.as_deref(), reveal);
    let hash = fingerprint_hash_value(fingerprint, reveal);
    let parent_hash = secret_value(fingerprint.parent_hash.as_deref(), reveal);
    let interfaces = if fingerprint.interfaces.is_empty() {
        "not provided".to_owned()
    } else {
        sanitize(&fingerprint.interfaces.join(", "), 160)
    };
    let mut lines = vec![
        Line::from("Source: USBGuard D-Bus device rule."),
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
        field("Serial", serial),
        field("Hash", hash),
        field("Parent hash", parent_hash),
        field("Interfaces", interfaces),
        field("Reject check", reject_detail(state, device.id)),
        field(
            "Permanent actions",
            "disabled: persistence cannot be verified through USBGuard 1.1.4 D-Bus".to_owned(),
        ),
    ];
    if let Some(error) = &device.parse_error {
        lines.push(Line::from(Span::styled(
            format!("Parse issue: {}", masked_text(error, 120)),
            Style::default().fg(Color::Yellow),
        )));
    }
    lines.push(Line::from(
        "Session ID is not a persistent identity; sensitive fields are masked by default.",
    ));
    lines
}

fn secret_value(value: Option<&str>, reveal: bool) -> String {
    match value {
        Some(secret) if reveal => sanitize(secret, 120),
        Some(_) => MASK.to_owned(),
        None => "not provided".to_owned(),
    }
}

fn fingerprint_hash_value(
    fingerprint: &crate::domain::identity::DeviceFingerprint,
    reveal: bool,
) -> String {
    match fingerprint.hash.as_deref() {
        Some(value) if reveal => {
            let validity = if fingerprint.has_valid_hash() {
                "valid format"
            } else {
                "unrecognized format"
            };
            format!("{} ({validity})", sanitize(value, 120))
        }
        Some(_) if fingerprint.has_valid_hash() => format!("{MASK} (valid format)"),
        Some(_) => format!("{MASK} (unrecognized format)"),
        None => "not provided".to_owned(),
    }
}

fn field<'a>(label: &'a str, value: String) -> Line<'a> {
    Line::from(vec![
        Span::styled(format!("{label}: "), Style::default().fg(Color::DarkGray)),
        Span::raw(value),
    ])
}
