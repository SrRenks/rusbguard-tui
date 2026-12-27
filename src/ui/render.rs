use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Tabs};

use crate::domain::state::ConnectionStatus;
use crate::ui::app::{App, Tab};
use crate::ui::privacy::display_text;
use crate::ui::views;

pub const MIN_TERMINAL_WIDTH: u16 = 60;
pub const MIN_TERMINAL_HEIGHT: u16 = 16;

pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    if area.width < MIN_TERMINAL_WIDTH || area.height < MIN_TERMINAL_HEIGHT {
        frame.render_widget(
            Paragraph::new(format!(
                "Terminal too small. Need at least {MIN_TERMINAL_WIDTH}x{MIN_TERMINAL_HEIGHT}."
            )),
            area,
        );
        return;
    }
    if let Some(modal) = app.modal() {
        views::modal::render(frame, app, modal, area);
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(3),
        ])
        .split(area);
    render_header(frame, app, chunks[0]);
    render_body(frame, app, chunks[1]);
    render_footer(frame, app, chunks[2]);
}

fn render_header(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let connection = match app.state().status() {
        ConnectionStatus::Disconnected => "disconnected",
        ConnectionStatus::Connecting => "connecting",
        ConnectionStatus::Connected => "connected",
    };
    let freshness = if app.state().devices_are_fresh()
        && app.state().rules_are_fresh()
        && app.state().parameter_is_fresh()
        && app.state().reject_analysis_is_settled()
    {
        "fresh"
    } else if app.state().device_count() > 0 || !app.state().rules().is_empty() {
        "STALE"
    } else {
        "no data"
    };
    let hold = if app.hold().is_some() { " | HOLD" } else { "" };
    let revealed = if app.reveal_sensitive() {
        " | REVEALED"
    } else {
        ""
    };
    let title = format!(" USBGuard TUI | D-Bus: {connection} | data: {freshness}{hold}{revealed} ");
    let tabs: Vec<Line> = Tab::ALL
        .iter()
        .map(|tab| Line::from(format!(" {} ", tab.title())))
        .collect();
    let tabs = Tabs::new(tabs)
        .select(app.tab().index())
        .block(views::panel(title))
        .divider(" ")
        .highlight_style(
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        );
    frame.render_widget(tabs, area);
}

fn render_body(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    match app.tab() {
        Tab::Devices => views::devices::render(frame, app, area),
        Tab::Events => views::events::render(frame, app, area),
        Tab::Rules => views::rules::render(frame, app, area),
        Tab::Diagnostics => views::diagnostics::render(frame, app, area),
        Tab::Topology => views::topology::render(frame, app, area),
    }
}

fn render_footer(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let status = status_line(app);
    let context = context_keys(app);
    let global = Span::styled(
        "q quit | r refresh | 1-5 tabs | Tab cycle | Up/Down select",
        Style::default().fg(Color::DarkGray),
    );
    frame.render_widget(
        Paragraph::new(vec![status, context, Line::from(global)]),
        area,
    );
}

fn status_line(app: &App) -> Line<'static> {
    if let Some(hold) = app.hold() {
        let text = if hold.is_reconciled() {
            "MUTATION HOLD ACTIVE: reconciled; press h to acknowledge before new mutations."
        } else {
            "MUTATION HOLD ACTIVE: waiting for fresh reconciliation; mutations blocked."
        };
        return Line::from(Span::styled(
            text,
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
        ));
    }
    let state = app.state();
    match state.status() {
        ConnectionStatus::Disconnected => {
            let detail = state
                .last_error()
                .map(|error| display_text(error, 100, app.reveal_sensitive()))
                .unwrap_or_else(|| "no detail".to_owned());
            return Line::from(Span::styled(
                format!("D-Bus disconnected: {detail}. Mutations unavailable."),
                Style::default().fg(Color::Yellow),
            ));
        }
        ConnectionStatus::Connecting => {
            return Line::from(Span::styled(
                "Connecting to the USBGuard D-Bus service...",
                Style::default().fg(Color::Yellow),
            ));
        }
        ConnectionStatus::Connected => {}
    }
    if let Some(notice) = app.notice() {
        return Line::from(Span::styled(
            display_text(notice, 120, app.reveal_sensitive()),
            Style::default().fg(Color::Cyan),
        ));
    }
    if state.status() == ConnectionStatus::Connected && !state.is_mutation_ready() {
        return Line::from(Span::styled(
            "Cached data is STALE or incomplete; mutations disabled until fresh.",
            Style::default().fg(Color::Yellow),
        ));
    }
    if app.reveal_sensitive() {
        return Line::from(Span::styled(
            "SENSITIVE VALUES REVEALED for this view; press v to hide.",
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
        ));
    }
    Line::from(Span::styled(
        "Ready. Temporary mutations require explicit confirmation; permanent actions disabled.",
        Style::default().fg(Color::DarkGray),
    ))
}

fn context_keys(app: &App) -> Line<'static> {
    let keys = match app.tab() {
        Tab::Devices if app.show_inspector() => {
            "Inspector: i/Esc back | Enter/i toggle | PgUp/PgDn scroll | v reveal | ? help"
        }
        Tab::Devices => "a allow | b block | Enter/i details | v reveal | ? help",
        Tab::Events => "PgUp/PgDn scroll | v reveal | ? help",
        Tab::Rules => "x remove | v reveal | ? help",
        Tab::Diagnostics => "v reveal | ? help",
        Tab::Topology if app.show_inspector() => {
            "Details: i/Esc back | Enter/i toggle | PgUp/PgDn scroll | v reveal | ? help"
        }
        Tab::Topology => {
            "Up/Down move | Left/Right fold | Space fold | a/b | Enter/i details | ? help"
        }
    };
    Line::from(Span::styled(keys, Style::default().fg(Color::DarkGray)))
}
