use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use crate::domain::rule_syntax::PolicyTarget;
use crate::domain::state::ConnectionStatus;
use crate::ui::app::App;
use crate::ui::privacy::display_text;
use crate::ui::text::{format_age, sanitize};
use crate::ui::theme::Theme;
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
    let reject_style = match state.reject_analysis() {
        None => theme_for(app).warning(),
        Some(analysis)
            if !analysis.failed_rule_ids.is_empty()
                || !analysis.unparseable_rule_ids.is_empty() =>
        {
            theme_for(app).warning()
        }
        Some(_) => theme_for(app).success(),
    };
    let hold = match app.hold() {
        Some(hold) => format!(
            "active operation #{} (reconciled: {})",
            hold.operation_id().get(),
            hold.is_reconciled()
        ),
        None => "none".to_owned(),
    };
    let hold_style = match app.hold() {
        None => theme_for(app).muted(),
        Some(hold) if hold.is_reconciled() => theme_for(app).warning(),
        Some(_) => theme_for(app).danger(),
    };
    let operation_style = if app.operation_pending() || app.awaiting_offer() {
        theme_for(app).warning()
    } else {
        theme_for(app).success()
    };
    let operation = if app.operation_pending() {
        "mutation in progress; outcome pending"
    } else if app.awaiting_offer() {
        "offer request in progress"
    } else {
        "idle"
    };
    let theme = app.theme();
    let connection_style = match state.status() {
        ConnectionStatus::Connected => theme.success(),
        ConnectionStatus::Connecting => theme.warning(),
        ConnectionStatus::Disconnected => theme.danger(),
    };
    let implicit_target_style = theme.policy_target(
        state
            .implicit_policy_target()
            .and_then(PolicyTarget::from_word),
    );
    let sensitive_style = if app.reveal_sensitive() {
        theme.danger()
    } else {
        theme.muted()
    };
    let last_error_style = if state.last_error().is_some() {
        theme.danger()
    } else {
        theme.muted()
    };
    let mut lines = vec![
        line(
            theme,
            "Mode",
            "Guarded temporary mutations enabled; permanent device actions are manual warning and CLI commands; rule creation disabled",
        ),
        line(theme, "Backend", "D-Bus org.usbguard1 via zbus"),
        line_styled(theme, "Connection", connection, connection_style),
        line(
            theme,
            "Authorization",
            "Polkit via D-Bus; auto agent default (session agent, or temporary pkttyagent on local TTY); --auth-agent external forces existing agent (no pkexec or sudo)".to_owned(),
        ),
        line(theme, "Session display", app.session().display_summary()),
        line(theme, "Session transport", app.session().transport_summary()),
        line(theme, "pkttyagent", app.session().pkttyagent_summary()),
        line(theme, "Polkit guidance", app.session().polkit_guidance()),
        line_styled(
            theme,
            "Devices fresh",
            if state.devices_are_fresh() {
                "yes"
            } else {
                "no"
            },
            theme.freshness(state.devices_are_fresh()),
        ),
        line_styled(
            theme,
            "Rules fresh",
            if state.rules_are_fresh() { "yes" } else { "no" },
            theme.freshness(state.rules_are_fresh()),
        ),
        line_styled(
            theme,
            "Parameter fresh",
            if state.parameter_is_fresh() {
                "yes"
            } else {
                "no"
            },
            theme.freshness(state.parameter_is_fresh()),
        ),
        line_styled(
            theme,
            "Reject settled",
            if state.reject_analysis_is_settled() {
                "yes"
            } else {
                "no"
            },
            theme.freshness(state.reject_analysis_is_settled()),
        ),
        line_styled(
            theme,
            "Last device sync",
            format_age(state.last_device_sync()),
            theme.muted(),
        ),
        line_styled(
            theme,
            "Last rule sync",
            format_age(state.last_rule_sync()),
            theme.muted(),
        ),
        line_styled(
            theme,
            "Counts",
            format!(
                "{} devices, {} rules, {} in-memory events, {} omitted",
                state.device_count(),
                state.rules().len(),
                state.events().len(),
                state.events_dropped()
            ),
            theme.accent(),
        ),
        line_styled(theme, "Reject analysis", reject_summary, reject_style),
        line_styled(theme, "Operation state", operation, operation_style),
        line_styled(theme, "Mutation hold", hold, hold_style),
        line_styled(
            theme,
            "Sensitive data",
            if app.reveal_sensitive() {
                "REVEALED for this view (press v to hide)"
            } else {
                "masked by default"
            },
            sensitive_style,
        ),
        line_styled(
            theme,
            "ImplicitPolicyTarget",
            state
                .implicit_policy_target()
                .map(|value| sanitize(value, 80))
                .unwrap_or_else(|| "unavailable".to_owned()),
            implicit_target_style,
        ),
        line_styled(
            theme,
            "Last error",
            state
                .last_error()
                .map(|error| display_text(error, 300, app.reveal_sensitive()))
                .unwrap_or_else(|| "none".to_owned()),
            last_error_style,
        ),
        line_styled(
            theme,
            "Policy persistence",
            "existing rules and rule removal are Unknown; no persistence is inferred",
            theme.warning(),
        ),
        line_styled(
            theme,
            "Phase 2 scope",
            "temporary allow/block only; existing daemon rules are not removable",
            theme.muted(),
        ),
    ];
    let title = if app.search_active() {
        format!(
            " Diagnostics | search \"{}\" ",
            sanitize(app.search_query(), 32)
        )
    } else {
        " Diagnostics ".to_owned()
    };
    if app.search_active() {
        lines.retain(|line| {
            let text: String = line
                .spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect();
            app.search_matches(&text)
        });
        if lines.is_empty() {
            frame.render_widget(
                Paragraph::new(format!(
                    "No diagnostics entries match search \"{}\".",
                    sanitize(app.search_query(), 40)
                ))
                .block(panel(title)),
                area,
            );
            return;
        }
    }
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .block(panel(title)),
        area,
    );
}

fn theme_for(app: &App) -> Theme {
    app.theme()
}

fn line<'a>(theme: Theme, label: &'a str, value: impl Into<String>) -> Line<'a> {
    line_styled(theme, label, value, theme.base())
}

fn line_styled<'a>(
    theme: Theme,
    label: &'a str,
    value: impl Into<String>,
    style: Style,
) -> Line<'a> {
    Line::from(vec![
        Span::styled(format!("{label}: "), theme.field_label()),
        Span::styled(value.into(), style),
    ])
}
