use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState};

use crate::domain::EventRecord;
use crate::domain::state::EventKind;
use crate::ui::app::App;
use crate::ui::privacy::display_text;
use crate::ui::theme::Theme;
use crate::ui::views::{panel, target_text};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let state = app.state();
    let visible = app.visible_events();
    let search_suffix = if app.search_active() {
        format!(
            " | search \"{}\"",
            crate::ui::text::sanitize(app.search_query(), 32)
        )
    } else {
        String::new()
    };
    let filter_suffix = app
        .event_filter_summary()
        .map(|summary| format!(" | {summary}"))
        .unwrap_or_default();
    let filtering = app.search_active() || app.event_filters_active();
    let title = if filtering {
        format!(
            " Events ({}/{}){}{} ",
            visible.len(),
            state.events().len(),
            search_suffix,
            filter_suffix
        )
    } else {
        format!(" Events ({}) ", state.events().len())
    };
    let events: Vec<&EventRecord> = visible.iter().rev().copied().collect();
    if events.is_empty() {
        let message = if app.search_active() && app.event_filters_active() {
            "No events match the current search and filter."
        } else if app.search_active() {
            "No events match search."
        } else if app.event_filters_active() {
            "No events match the active filter."
        } else if state.events_dropped() == 0 {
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
            Paragraph::new(Line::from(warning)).style(app.theme().warning()),
            chunks[0],
        );
        chunks[1]
    } else {
        area
    };

    let reveal = app.reveal_sensitive();
    let compact = area.width < 60;
    let theme = app.theme();
    let rows = events.iter().map(|event| {
        let device = match (event.device_id, &event.device_label) {
            (Some(id), Some(label)) => {
                format!("#{id} {}", display_text(label, 40, reveal))
            }
            (Some(id), None) => format!("#{id}"),
            (None, _) => "-".to_owned(),
        };
        let change = change_line(theme, event);
        let rule_id = event
            .rule_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "-".to_owned());
        let rule_style = if event.rule_id.is_some() {
            theme.accent()
        } else {
            theme.muted()
        };
        let detail = event
            .detail
            .as_deref()
            .map(|detail| display_text(detail, 80, reveal))
            .unwrap_or_default();
        if compact {
            Row::new(vec![
                Cell::from(event.kind.as_str()).style(event_kind_style(theme, event.kind)),
                Cell::from(device),
                Cell::from(change),
            ])
        } else {
            Row::new(vec![
                Cell::from(event.sequence.to_string()).style(theme.muted()),
                Cell::from(event.kind.as_str()).style(event_kind_style(theme, event.kind)),
                Cell::from(device),
                Cell::from(change),
                Cell::from(rule_id).style(rule_style),
                Cell::from(detail).style(theme.muted()),
            ])
        }
    });
    let headers = if compact {
        vec!["Kind", "Device", "Target"]
    } else {
        vec!["#", "Kind", "Device", "Target", "Rule", "Detail"]
    };
    let header = Row::new(headers).style(app.theme().heading());
    let selected_sequence = app.selected_event_sequence();
    let selected = selected_sequence
        .and_then(|sequence| events.iter().position(|event| event.sequence == sequence));
    let constraints = if compact {
        vec![
            Constraint::Length(13),
            Constraint::Min(11),
            Constraint::Length(10),
        ]
    } else {
        vec![
            Constraint::Length(5),
            Constraint::Length(17),
            Constraint::Min(18),
            Constraint::Length(18),
            Constraint::Length(6),
            Constraint::Min(14),
        ]
    };
    let table = Table::new(rows, constraints)
        .header(header)
        .block(panel(title))
        .column_spacing(1)
        .highlight_symbol("> ")
        .row_highlight_style(app.theme().selection());
    let mut state = TableState::new().with_selected(selected);
    frame.render_stateful_widget(table, table_area, &mut state);
}

pub(crate) fn change_line(theme: Theme, event: &EventRecord) -> Line<'static> {
    let mut spans = Vec::new();
    match (event.old_target, event.new_target) {
        (Some(old), Some(new)) => {
            spans.push(Span::styled(
                target_text(Some(old)).to_owned(),
                theme.target(Some(old)),
            ));
            spans.push(Span::styled(" -> ", theme.muted()));
            spans.push(Span::styled(
                target_text(Some(new)).to_owned(),
                theme.target(Some(new)),
            ));
        }
        (None, Some(new)) => {
            spans.push(Span::styled("-> ", theme.muted()));
            spans.push(Span::styled(
                target_text(Some(new)).to_owned(),
                theme.target(Some(new)),
            ));
        }
        (Some(old), None) => {
            spans.push(Span::styled(
                target_text(Some(old)).to_owned(),
                theme.target(Some(old)),
            ));
            spans.push(Span::styled(" ->", theme.muted()));
        }
        (None, None) => spans.push(Span::styled("-", theme.muted())),
    }
    Line::from(spans)
}

pub(crate) fn event_kind_style(theme: Theme, kind: EventKind) -> Style {
    match kind {
        EventKind::Present => theme.muted(),
        EventKind::Insert | EventKind::PolicyApplied => theme.success(),
        EventKind::Update | EventKind::PolicyChanged | EventKind::ParameterChanged => {
            theme.accent()
        }
        EventKind::Remove => theme.warning(),
        EventKind::Exception
        | EventKind::SubscriptionLost
        | EventKind::ProtocolError
        | EventKind::ServiceOwnerChanged
        | EventKind::SignalGap => theme.danger(),
    }
}
