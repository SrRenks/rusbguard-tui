use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use crate::domain::state::ConnectionStatus;
use crate::ui::app::App;
use crate::ui::text::{format_age, sanitize};
use crate::ui::views::panel;

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let state = app.state();
    let connection = match state.status() {
        ConnectionStatus::Disconnected => "disconnected",
        ConnectionStatus::Connecting => "connecting",
        ConnectionStatus::Connected => "connected",
    };
    let reject_summary = match state.reject_analysis() {
        None => "not evaluated".to_owned(),
        Some(analysis) => format!(
            "{} candidate rule(s), {} failed probe(s), {} unparseable rule(s)",
            analysis.candidates.len(),
            analysis.failed_rule_ids.len(),
            analysis.unparseable_rule_ids.len()
        ),
    };
    let lines = vec![
        line(
            "Mode",
            "READ ONLY — no device or policy mutation is reachable",
        ),
        line("Backend", "D-Bus org.usbguard1 via zbus"),
        line("Connection", connection),
        line(
            "Devices fresh",
            if state.devices_are_fresh() {
                "yes"
            } else {
                "no"
            },
        ),
        line(
            "Rules fresh",
            if state.rules_are_fresh() { "yes" } else { "no" },
        ),
        line("Last device sync", format_age(state.last_device_sync())),
        line("Last rule sync", format_age(state.last_rule_sync())),
        line(
            "Counts",
            format!(
                "{} devices, {} rules, {} in-memory events",
                state.device_count(),
                state.rules().len(),
                state.events().len()
            ),
        ),
        line(
            "ImplicitPolicyTarget",
            state
                .implicit_policy_target()
                .map(|value| sanitize(value, 80))
                .unwrap_or_else(|| "unavailable".to_owned()),
        ),
        line("Reject analysis", reject_summary),
        line(
            "Last error",
            state
                .last_error()
                .map(|error| sanitize(error, 300))
                .unwrap_or_else(|| "none".to_owned()),
        ),
        line(
            "Policy persistence",
            "existing rules are Unknown by definition; none is inferred",
        ),
        line(
            "Phase 1 scope",
            "read-only foundation; no authorization or rule mutations",
        ),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .block(panel(" Diagnostics (read-only) ")),
        area,
    );
}

fn line<'a>(label: &'a str, value: impl Into<String>) -> Line<'a> {
    Line::from(vec![
        Span::styled(format!("{label}: "), Style::default().fg(Color::DarkGray)),
        Span::raw(value.into()),
    ])
}
