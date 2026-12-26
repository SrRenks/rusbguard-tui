use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState};

use crate::domain::EventRecord;
use crate::ui::app::App;
use crate::ui::text::sanitize;
use crate::ui::views::{panel, target_text};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let state = app.state();
    let events: Vec<&EventRecord> = state.events().iter().rev().collect();
    let title = format!(" Events ({}) ", events.len());
    if events.is_empty() {
        frame.render_widget(
            Paragraph::new("No events received in this session.").block(panel(title)),
            area,
        );
        return;
    }

    let rows = events.iter().map(|event| {
        let device = match (event.device_id, &event.device_label) {
            (Some(id), Some(label)) => format!("#{id} {}", sanitize(label, 40)),
            (Some(id), None) => format!("#{id}"),
            (None, _) => "-".to_owned(),
        };
        let change = change_text(event);
        let rule_id = event
            .rule_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "-".to_owned());
        let detail = event
            .detail
            .as_deref()
            .map(|detail| sanitize(detail, 80))
            .unwrap_or_default();
        Row::new(vec![
            Cell::from(event.sequence.to_string()),
            Cell::from(event.kind.as_str()),
            Cell::from(device),
            Cell::from(change),
            Cell::from(rule_id),
            Cell::from(detail),
        ])
    });
    let header = Row::new(vec!["#", "Kind", "Device", "Target", "Rule", "Detail"])
        .style(Style::default().add_modifier(Modifier::BOLD));
    let table = Table::new(
        rows,
        [
            Constraint::Length(5),
            Constraint::Length(17),
            Constraint::Min(18),
            Constraint::Length(18),
            Constraint::Length(6),
            Constraint::Min(14),
        ],
    )
    .header(header)
    .block(panel(title))
    .column_spacing(1)
    .highlight_symbol("▶ ")
    .row_highlight_style(Style::default().fg(Color::Black).bg(Color::Cyan));
    let mut state = TableState::new().with_selected(Some(app.selected_event()));
    frame.render_stateful_widget(table, area, &mut state);
}

fn change_text(event: &EventRecord) -> String {
    match (event.old_target, event.new_target) {
        (Some(old), Some(new)) => {
            format!("{} -> {}", target_text(Some(old)), target_text(Some(new)))
        }
        (None, Some(new)) => format!("-> {}", target_text(Some(new))),
        (Some(old), None) => format!("{} ->", target_text(Some(old))),
        (None, None) => "-".to_owned(),
    }
}
