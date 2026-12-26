use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState};

use crate::domain::EventRecord;
use crate::ui::app::App;
use crate::ui::privacy::display_text;
use crate::ui::views::{panel, target_text};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let state = app.state();
    let events: Vec<&EventRecord> = state.events().iter().rev().collect();
    let title = format!(" Events ({}) ", events.len());
    if events.is_empty() {
        let message = if state.events_dropped() == 0 {
            "No events received in this session."
        } else {
            "No retained events; earlier history was truncated."
        };
        frame.render_widget(Paragraph::new(message).block(panel(title)), area);
        return;
    }

    let table_area = if state.events_dropped() > 0 {
        let chunks = Layout::default()
            .direction(ratatui::layout::Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(1)])
            .split(area);
        let warning = format!(
            "History gap: {} older event(s) omitted; event history is incomplete.",
            state.events_dropped()
        );
        frame.render_widget(
            Paragraph::new(Line::from(warning)).style(Style::default().fg(Color::Yellow)),
            chunks[0],
        );
        chunks[1]
    } else {
        area
    };

    let reveal = app.reveal_sensitive();
    let rows = events.iter().map(|event| {
        let device = match (event.device_id, &event.device_label) {
            (Some(id), Some(label)) => {
                format!("#{id} {}", display_text(label, 40, reveal))
            }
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
            .map(|detail| display_text(detail, 80, reveal))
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
    frame.render_stateful_widget(table, table_area, &mut state);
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
