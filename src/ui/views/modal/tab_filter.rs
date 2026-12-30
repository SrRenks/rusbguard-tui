use ratatui::text::{Line, Span};

use crate::ui::app::App;
use crate::ui::modal::{EventFilterModal, RuleFilterModal};
use crate::ui::tab_filter::{EventFilterState, RuleFilterState};

use super::heading;

pub(super) fn event_filter_lines(
    app: &App,
    modal: &EventFilterModal,
    compact: bool,
) -> Vec<Line<'static>> {
    let mut lines = if compact {
        Vec::new()
    } else {
        vec![heading("Filter Events".to_owned())]
    };
    for row in 0..EventFilterState::ROWS {
        lines.push(filter_row(
            app,
            modal.row == row,
            EventFilterState::row_label(row),
            modal.draft.row_value(row),
        ));
    }
    if !compact {
        let matches = app.match_count_for_event_filter(&modal.draft);
        lines.push(Line::from(format!(
            "Matches: {matches} of {} event(s).",
            app.state().events().len()
        )));
        lines.push(Line::from(
            "Columns: Kind, Target change, Device presence, Rule presence.",
        ));
    }
    lines
}

pub(super) fn rule_filter_lines(
    app: &App,
    modal: &RuleFilterModal,
    compact: bool,
) -> Vec<Line<'static>> {
    let mut lines = if compact {
        Vec::new()
    } else {
        vec![heading("Filter Rules".to_owned())]
    };
    for row in 0..RuleFilterState::ROWS {
        lines.push(filter_row(
            app,
            modal.row == row,
            RuleFilterState::row_label(row),
            modal.draft.row_value(row),
        ));
    }
    if !compact {
        let matches = app.match_count_for_rule_filter(&modal.draft);
        lines.push(Line::from(format!(
            "Matches: {matches} of {} rule(s).",
            app.state().rules().len()
        )));
        lines.push(Line::from(
            "Columns: Target, Persistence, Provenance, Parse status.",
        ));
    }
    lines
}

fn filter_row(app: &App, selected: bool, label: &str, value: String) -> Line<'static> {
    let marker = if selected { ">" } else { " " };
    let label = format!("{marker} {:<11}", label);
    if selected {
        Line::from(vec![
            Span::styled(label, app.theme().focus()),
            Span::raw(" "),
            Span::styled(value, app.theme().focus()),
        ])
    } else {
        Line::from(vec![
            Span::styled(label, app.theme().field_label()),
            Span::raw(" "),
            Span::raw(value),
        ])
    }
}

pub(super) fn filter_footer(kind: &str, compact: bool) -> Vec<Line<'static>> {
    if compact {
        vec![
            Line::from("Up/Down row  Left/Right value"),
            Line::from("Enter apply  Esc cancel  c clear"),
        ]
    } else {
        vec![
            Line::from("Up/Down row | Left/Right value | Enter apply | Esc cancel"),
            Line::from(format!("{kind} filters combine with / search; c clears.")),
        ]
    }
}
