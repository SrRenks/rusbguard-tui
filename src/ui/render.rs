use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Tabs};

use crate::domain::state::ConnectionStatus;
use crate::ui::app::{App, DeviceView, Tab};
use crate::ui::modal::Modal;
use crate::ui::privacy::display_text;
use crate::ui::text::sanitize;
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
    let search_editing = matches!(app.modal(), Some(Modal::Search(_)));
    if let Some(modal) = app.modal()
        && !search_editing
    {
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
    render_footer(frame, app, chunks[2], search_editing);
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
    let search = if app.search_active() {
        format!(" | search \"{}\"", sanitize(app.search_query(), 32))
    } else {
        String::new()
    };
    let title =
        format!(" USBGuard TUI | D-Bus: {connection} | data: {freshness}{hold}{revealed}{search} ");
    let tabs: Vec<Line> = Tab::ALL
        .iter()
        .map(|tab| Line::from(format!(" {} ", tab.title())))
        .collect();
    let tabs = Tabs::new(tabs)
        .select(app.tab().index())
        .block(views::panel(title))
        .divider(" ")
        .highlight_style(app.theme().selection());
    frame.render_widget(tabs, area);
}

fn render_body(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    match app.tab() {
        Tab::Devices => views::devices::render(frame, app, area),
        Tab::Events => views::events::render(frame, app, area),
        Tab::Rules => views::rules::render(frame, app, area),
        Tab::Diagnostics => views::diagnostics::render(frame, app, area),
    }
}

fn render_footer(frame: &mut Frame, app: &App, area: ratatui::layout::Rect, search_editing: bool) {
    let (status, context) = if search_editing {
        (search_bar_line(app), search_controls_line())
    } else {
        (status_line(app), context_keys(app))
    };
    let global = Span::styled(
        "q quit | r refresh | / search | 1-4 tabs | Tab cycle | Up/Down select",
        app.theme().muted(),
    );
    frame.render_widget(
        Paragraph::new(vec![status, context, Line::from(global)]),
        area,
    );
}

fn search_bar_line(app: &App) -> Line<'static> {
    let query = if app.search_query().is_empty() {
        "<type to search>_".to_owned()
    } else {
        format!("{}_", sanitize(app.search_query(), 40))
    };
    Line::from(vec![
        Span::styled("/ ", app.theme().accent()),
        Span::styled(query, app.theme().focus()),
        Span::raw("  "),
        Span::styled(app.search_summary(), app.theme().accent()),
    ])
}

fn search_controls_line() -> Line<'static> {
    Line::from("Enter apply | Esc cancel | Ctrl+U clear | live on all tabs")
}

fn status_line(app: &App) -> Line<'static> {
    if let Some(hold) = app.hold() {
        let text = if hold.is_reconciled() {
            "MUTATION HOLD ACTIVE: reconciled; press h to acknowledge before new mutations."
        } else {
            "MUTATION HOLD ACTIVE: waiting for fresh reconciliation; mutations blocked."
        };
        return Line::from(Span::styled(text, app.theme().danger()));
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
                app.theme().warning(),
            ));
        }
        ConnectionStatus::Connecting => {
            return Line::from(Span::styled(
                "Connecting to the USBGuard D-Bus service...",
                app.theme().warning(),
            ));
        }
        ConnectionStatus::Connected => {}
    }
    if let Some(notice) = app.notice() {
        return Line::from(Span::styled(
            display_text(notice, 120, app.reveal_sensitive()),
            app.theme().accent(),
        ));
    }
    if state.status() == ConnectionStatus::Connected && !state.is_mutation_ready() {
        return Line::from(Span::styled(
            "Cached data is STALE or incomplete; mutations disabled until fresh.",
            app.theme().warning(),
        ));
    }
    if app.reveal_sensitive() {
        return Line::from(Span::styled(
            "SENSITIVE VALUES REVEALED for this view; press v to hide.",
            app.theme().danger(),
        ));
    }
    Line::from(Span::styled(
        "Ready. Temporary mutations require explicit confirmation; permanent actions disabled.",
        app.theme().muted(),
    ))
}

fn context_keys(app: &App) -> Line<'static> {
    let keys = if app.search_active() && app.tab() != Tab::Devices {
        "Esc clear search | / edit search | v reveal | ? help"
    } else {
        match app.tab() {
            Tab::Devices if app.show_inspector() => {
                "Inspector: i/Esc back | Enter/i toggle | PgUp/PgDn scroll | v reveal | f filter | o order | c columns | ? help"
            }
            Tab::Devices if app.device_view() == DeviceView::Tree => {
                "a/b allow/block | Shift+A/B manual permanent | Enter/i details | t list | Left/Right/Space fold | / search | f filter | o order | c columns | ? help"
            }
            Tab::Devices => {
                "a allow | b block | Shift+A/B manual permanent | Enter/i details | t tree | v reveal | / search | f filter | o order | c columns | ? help"
            }
            Tab::Events => "PgUp/PgDn scroll | v reveal | / search | f filter | ? help",
            Tab::Rules => "x remove | v reveal | / search | f filter | ? help",
            Tab::Diagnostics => "v reveal | / search | ? help",
        }
    };
    Line::from(Span::styled(keys, app.theme().muted()))
}
