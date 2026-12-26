use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

use crate::ui::app::App;
use crate::ui::modal::{HoldModal, Modal, OfferModal, OutcomeModal};
use crate::ui::privacy::MASK;
use crate::ui::text::sanitize;
use crate::ui::views::panel;

mod offer;
mod result;

pub fn render(frame: &mut Frame, app: &App, modal: &Modal, area: Rect) {
    match modal {
        Modal::Offer(offer) => render_offer(frame, app, offer, area),
        Modal::Outcome(outcome) => render_outcome(frame, app, outcome, area),
        Modal::Hold(hold) => render_hold(frame, app, hold, area),
        Modal::Help => render_help(frame, area),
    }
}

fn render_offer(frame: &mut Frame, app: &App, modal: &OfferModal, area: Rect) {
    let title = if modal.is_rule_removal() {
        " Confirm rule removal "
    } else {
        " Confirm temporary action "
    };
    let lines = offer::offer_lines(app, modal);
    let buttons = offer::offer_buttons(modal);
    render_panel(frame, area, title, lines, buttons, modal.scroll);
}

fn render_outcome(frame: &mut Frame, app: &App, modal: &OutcomeModal, area: Rect) {
    let lines = result::outcome_lines(app, modal);
    let buttons = result::outcome_buttons(modal, app);
    render_panel(
        frame,
        area,
        " Operation outcome ",
        lines,
        buttons,
        modal.scroll,
    );
}

fn render_hold(frame: &mut Frame, app: &App, modal: &HoldModal, area: Rect) {
    let lines = result::hold_lines(app);
    let buttons = result::hold_buttons(modal, app);
    render_panel(frame, area, " Mutation hold ", lines, buttons, modal.scroll);
}

fn render_help(frame: &mut Frame, area: Rect) {
    let lines = help_lines();
    let footer = vec![
        Line::from("Esc or ? closes help."),
        Line::from("All mutations require an explicit offer and confirmation."),
    ];
    render_panel(frame, area, " Help ", lines, footer, 0);
}

fn render_panel(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    lines: Vec<Line<'static>>,
    footer: Vec<Line<'static>>,
    scroll: u16,
) {
    frame.render_widget(Clear, area);
    let block = panel(title);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let chunks = Layout::default()
        .direction(ratatui::layout::Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(2)])
        .split(inner);
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .scroll((scroll, 0)),
        chunks[0],
    );
    frame.render_widget(Paragraph::new(footer), chunks[1]);
}

fn help_lines() -> Vec<Line<'static>> {
    vec![
        heading("Keyboard help".to_owned()),
        Line::from("q / Ctrl+C: quit when no mutation or hold is active."),
        Line::from("r: request refresh. 1-4 or Tab/Shift+Tab: switch tabs."),
        Line::from("Up/Down or k/j: move selection."),
        Line::from("Devices: a temporary allow, b temporary block, i inspector, PgUp/PgDn scroll."),
        Line::from("Rules: x remove selected rule (only session-provenance rules are eligible)."),
        Line::from("v: toggle temporary sensitive-data reveal (resets on tab change)."),
        Line::from("h: review mutation hold. ?: help."),
        Line::from(
            "Confirmation modal: Cancel is focused first; Tab moves focus; Enter activates.",
        ),
        Line::from("Rule removal also requires typing the exact rule ID before Confirm."),
        Line::from("Permanent device actions are disabled because persistence cannot be verified."),
        Line::from("All mutations flow through the engine, guard, preflight and reconciliation."),
    ]
}

pub(super) fn heading(text: String) -> Line<'static> {
    Line::from(Span::styled(
        text,
        Style::default().add_modifier(Modifier::BOLD),
    ))
}

pub(super) fn field<'a>(label: &'a str, value: impl Into<String>) -> Line<'a> {
    Line::from(vec![
        Span::styled(format!("{label}: "), Style::default().fg(Color::DarkGray)),
        Span::raw(value.into()),
    ])
}

pub(super) fn button(focused: bool, label: &str) -> Span<'static> {
    if focused {
        Span::styled(
            format!("[ {label} ]"),
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::raw(format!("  {label}  "))
    }
}

pub(super) fn secret_text(value: Option<&str>, reveal: bool) -> String {
    match value {
        Some(secret) if reveal => sanitize(secret, 120),
        Some(_) => MASK.to_owned(),
        None => "not provided".to_owned(),
    }
}
