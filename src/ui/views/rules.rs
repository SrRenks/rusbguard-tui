use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState};

use crate::ui::app::App;
use crate::ui::privacy::masked_text;
use crate::ui::text::sanitize;
use crate::ui::views::{panel, policy_target_text};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let state = app.state();
    let rules = app.visible_rules();
    let search_suffix = if app.search_active() {
        format!(" | search \"{}\"", sanitize(app.search_query(), 32))
    } else {
        String::new()
    };
    let filter_suffix = app
        .rule_filter_summary()
        .map(|summary| format!(" | {summary}"))
        .unwrap_or_default();
    let filtering = app.search_active() || app.rule_filters_active();
    let title = if filtering {
        format!(
            " Rules ({}/{}){}{} | existing persistence: unknown ",
            rules.len(),
            state.rules().len(),
            search_suffix,
            filter_suffix
        )
    } else {
        format!(
            " Rules ({}) | existing persistence: unknown ",
            state.rules().len()
        )
    };
    if rules.is_empty() {
        let message = if app.search_active() && app.rule_filters_active() {
            "No rules match the current search and filter."
        } else if app.search_active() {
            "No rules match search."
        } else if app.rule_filters_active() {
            "No rules match the active filter."
        } else if state.rules_are_fresh() {
            "No policy rules reported."
        } else {
            "No fresh rule data: waiting for D-Bus or permission."
        };
        frame.render_widget(Paragraph::new(message).block(panel(title)), area);
        return;
    }

    let compact = area.width < 60;
    let rows = rules.iter().map(|rule| {
        let target = rule.target.map(policy_target_text).unwrap_or("unknown");
        let persistence = rule.persistence.as_str();
        let provenance = if rule.is_session_added() {
            "session"
        } else {
            "unknown"
        };
        let rule_text = if app.reveal_sensitive() {
            sanitize(&rule.raw_text, 180)
        } else {
            masked_text(&rule.raw_text, 180)
        };
        if compact {
            Row::new(vec![
                Cell::from(rule.id.to_string()),
                Cell::from(target),
                Cell::from(rule_text),
            ])
        } else {
            Row::new(vec![
                Cell::from(rule.id.to_string()),
                Cell::from(target),
                Cell::from(persistence),
                Cell::from(provenance),
                Cell::from(rule_text),
            ])
        }
    });
    let headers = if compact {
        vec!["ID", "Target", "Rule"]
    } else {
        vec!["ID", "Target", "Persistence", "Provenance", "Rule"]
    };
    let header = Row::new(headers).style(app.theme().heading());
    let constraints = if compact {
        vec![
            Constraint::Length(5),
            Constraint::Length(8),
            Constraint::Min(15),
        ]
    } else {
        vec![
            Constraint::Length(6),
            Constraint::Length(10),
            Constraint::Length(12),
            Constraint::Length(10),
            Constraint::Min(20),
        ]
    };
    let table = Table::new(rows, constraints)
        .header(header)
        .block(panel(title))
        .column_spacing(1)
        .highlight_symbol("> ")
        .row_highlight_style(app.theme().selection());
    let mut state = TableState::new().with_selected(app.selected_visible_rule_index());
    frame.render_stateful_widget(table, area, &mut state);
}
