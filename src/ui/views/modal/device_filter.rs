use ratatui::text::{Line, Span};

use crate::ui::app::App;
use crate::ui::filter::{DeviceFilterModal, DeviceFilterState};

use super::heading;

pub(super) fn filter_lines(
    app: &App,
    modal: &DeviceFilterModal,
    compact: bool,
) -> Vec<Line<'static>> {
    let mut lines = if compact {
        Vec::new()
    } else {
        vec![heading("Filter Devices".to_owned())]
    };
    for row in 0..DeviceFilterState::ROWS {
        let selected = row == modal.row;
        let marker = if selected { ">" } else { " " };
        let label = format!("{marker} {:<11}", DeviceFilterState::row_label(row));
        let value = modal.draft.row_value(row);
        let line = if selected {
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
        };
        lines.push(line);
    }
    if !compact {
        let matches = app.match_count_for_device_filter(&modal.draft);
        lines.push(Line::from(format!(
            "Matches: {matches} of {} device(s).",
            app.state().device_count()
        )));
        lines.push(Line::from(
            "Place: E external | I internal | R root hub | ? unknown",
        ));
    }
    lines
}

pub(super) fn filter_footer(compact: bool) -> Vec<Line<'static>> {
    if compact {
        vec![
            Line::from("Up/Down row  Left/Right value"),
            Line::from("Enter apply  Esc cancel  c clear"),
        ]
    } else {
        vec![
            Line::from("Up/Down row | Left/Right value | Enter apply | Esc cancel"),
            Line::from("c clears all; filters combine with / search."),
        ]
    }
}
