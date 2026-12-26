use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use crate::domain::state::ConnectionStatus;
use crate::ui::app::App;
use crate::ui::privacy::display_text;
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
        Some(analysis) => {
            let candidate_rules = analysis
                .candidates
                .values()
                .filter(|devices| !devices.is_empty())
                .count();
            format!(
                "{} probed reject rule(s), {} with candidate devices, {} failed probe(s), {} unparseable rule(s)",
                analysis.candidates.len(),
                candidate_rules,
                analysis.failed_rule_ids.len(),
                analysis.unparseable_rule_ids.len()
            )
        }
    };
    let hold = match app.hold() {
        Some(hold) => format!(
            "active operation #{} (reconciled: {})",
            hold.operation_id().get(),
            hold.is_reconciled()
        ),
        None => "none".to_owned(),
    };
    let operation = if app.operation_pending() {
        "mutation in progress; outcome pending"
    } else if app.awaiting_offer() {
        "offer request in progress"
    } else {
        "idle"
    };
    let lines = vec![
        line(
            "Mode",
            "Guarded temporary mutations enabled; permanent device actions and rule creation disabled",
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
        line(
            "Parameter fresh",
            if state.parameter_is_fresh() {
                "yes"
            } else {
                "no"
            },
        ),
        line(
            "Reject settled",
            if state.reject_analysis_is_settled() {
                "yes"
            } else {
                "no"
            },
        ),
        line("Last device sync", format_age(state.last_device_sync())),
        line("Last rule sync", format_age(state.last_rule_sync())),
        line(
            "Counts",
            format!(
                "{} devices, {} rules, {} in-memory events, {} omitted",
                state.device_count(),
                state.rules().len(),
                state.events().len(),
                state.events_dropped()
            ),
        ),
        line("Reject analysis", reject_summary),
        line("Operation state", operation),
        line("Mutation hold", hold),
        line(
            "Sensitive data",
            if app.reveal_sensitive() {
                "REVEALED for this view (press v to hide)"
            } else {
                "masked by default"
            },
        ),
        line(
            "ImplicitPolicyTarget",
            state
                .implicit_policy_target()
                .map(|value| sanitize(value, 80))
                .unwrap_or_else(|| "unavailable".to_owned()),
        ),
        line(
            "Last error",
            state
                .last_error()
                .map(|error| display_text(error, 300, app.reveal_sensitive()))
                .unwrap_or_else(|| "none".to_owned()),
        ),
        line(
            "Policy persistence",
            "existing rules and rule removal are Unknown; no persistence is inferred",
        ),
        line(
            "Phase 2 scope",
            "temporary allow/block only; existing daemon rules are not removable",
        ),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .block(panel(" Diagnostics ")),
        area,
    );
}

fn line<'a>(label: &'a str, value: impl Into<String>) -> Line<'a> {
    Line::from(vec![
        Span::styled(format!("{label}: "), Style::default().fg(Color::DarkGray)),
        Span::raw(value.into()),
    ])
}
