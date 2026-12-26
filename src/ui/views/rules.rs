use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState};

use crate::domain::RuleRecord;
use crate::ui::app::App;
use crate::ui::text::sanitize;
use crate::ui::views::{panel, policy_target_text};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let rules: Vec<&RuleRecord> = app.state().rules().iter().collect();
    let title = format!(" Rules ({}) | existing persistence: unknown ", rules.len());
    if rules.is_empty() {
        frame.render_widget(
            Paragraph::new("No policy rules reported.").block(panel(title)),
            area,
        );
        return;
    }

    let rows = rules.iter().map(|rule| {
        let target = rule.target.map(policy_target_text).unwrap_or("unknown");
        let persistence = rule.persistence.as_str();
        Row::new(vec![
            Cell::from(rule.id.to_string()),
            Cell::from(target),
            Cell::from(persistence),
            Cell::from(sanitize(&rule.raw_text, 180)),
        ])
    });
    let header = Row::new(vec!["ID", "Target", "Persistence", "Rule"])
        .style(Style::default().add_modifier(Modifier::BOLD));
    let table = Table::new(
        rows,
        [
            Constraint::Length(6),
            Constraint::Length(10),
            Constraint::Length(12),
            Constraint::Min(20),
        ],
    )
    .header(header)
    .block(panel(title))
    .column_spacing(1)
    .highlight_symbol("▶ ")
    .row_highlight_style(Style::default().fg(Color::Black).bg(Color::Cyan));
    let mut state = TableState::new().with_selected(Some(app.selected_rule()));
    frame.render_stateful_widget(table, area, &mut state);
}
