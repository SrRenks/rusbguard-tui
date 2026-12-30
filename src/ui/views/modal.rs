use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

use crate::ui::app::App;
use crate::ui::filter::DeviceFilterModal;
use crate::ui::modal::{EventFilterModal, RuleFilterModal};
use crate::ui::modal::{
    HoldModal, Modal, OfferModal, OutcomeModal, PermanentWarningModal, SearchModal,
};
use crate::ui::privacy::MASK;
use crate::ui::text::sanitize;
use crate::ui::theme::Theme;
use crate::ui::views::panel;

mod device_filter;
mod offer;
mod permanent;
mod result;
mod tab_filter;

pub fn render(frame: &mut Frame, app: &App, modal: &Modal, area: Rect) {
    match modal {
        Modal::Offer(offer) => render_offer(frame, app, offer, area),
        Modal::Outcome(outcome) => render_outcome(frame, app, outcome, area),
        Modal::Hold(hold) => render_hold(frame, app, hold, area),
        Modal::Help(help) => render_help(frame, area, help.scroll),
        Modal::PermanentWarning(warning) => render_permanent_warning(frame, app, warning, area),
        Modal::Search(search) => render_search(frame, app, search, area),
        Modal::DeviceFilter(filter) => render_device_filter(frame, app, filter, area),
        Modal::EventFilter(filter) => render_event_filter(frame, app, filter, area),
        Modal::RuleFilter(filter) => render_rule_filter(frame, app, filter, area),
    }
}

fn render_event_filter(frame: &mut Frame, app: &App, modal: &EventFilterModal, area: Rect) {
    let lines = tab_filter::event_filter_lines(app, modal);
    let footer = tab_filter::filter_footer("Event");
    render_panel(frame, area, " Filter Events ", lines, footer, 0);
}

fn render_rule_filter(frame: &mut Frame, app: &App, modal: &RuleFilterModal, area: Rect) {
    let lines = tab_filter::rule_filter_lines(app, modal);
    let footer = tab_filter::filter_footer("Rule");
    render_panel(frame, area, " Filter Rules ", lines, footer, 0);
}

fn render_device_filter(frame: &mut Frame, app: &App, modal: &DeviceFilterModal, area: Rect) {
    let lines = device_filter::filter_lines(app, modal);
    let footer = device_filter::filter_footer();
    render_panel(frame, area, " Filter Devices ", lines, footer, 0);
}

fn render_search(frame: &mut Frame, app: &App, modal: &SearchModal, area: Rect) {
    let query = if app.search_query().is_empty() {
        "<type to filter>_".to_owned()
    } else {
        format!("{}_", sanitize(app.search_query(), 120))
    };
    let lines = vec![
        Line::from("Search filters Devices, Events, Rules and Diagnostics."),
        Line::from(vec![
            Span::styled("Query: ", app.theme().field_label()),
            Span::styled(query, app.theme().focus()),
        ]),
        Line::from(format!(
            "Active tab: {} | Enter apply | Esc cancel | Backspace edit | Ctrl+U clear",
            app.tab().title()
        )),
    ];
    let footer = vec![
        Line::from("Enter: apply search | Esc: cancel and restore previous query"),
        Line::from("Type to filter live; search text is read-only and never sent to the backend."),
    ];
    let _ = modal;
    render_panel(frame, area, " Search ", lines, footer, 0);
}

fn render_permanent_warning(
    frame: &mut Frame,
    app: &App,
    modal: &PermanentWarningModal,
    area: Rect,
) {
    let lines = permanent::warning_lines(app, modal);
    let footer = permanent::warning_footer(app);
    render_panel(
        frame,
        area,
        " Permanent policy change warning ",
        lines,
        footer,
        modal.scroll,
    );
}

fn render_offer(frame: &mut Frame, app: &App, modal: &OfferModal, area: Rect) {
    let title = if modal.is_rule_removal() {
        " Confirm rule removal "
    } else {
        " Confirm temporary action "
    };
    let lines = offer::offer_lines(app, modal);
    let buttons = offer::offer_buttons(modal, app.theme());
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

fn render_help(frame: &mut Frame, area: Rect, scroll: u16) {
    let lines = help_lines();
    let footer = vec![
        Line::from("Esc/Enter/? close | PgUp/PgDn or Up/Down scroll."),
        Line::from("All mutations require an explicit offer and confirmation."),
    ];
    render_panel(frame, area, " Help ", lines, footer, scroll);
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
        Line::from("Up/Down or k/j: move selection. PgUp/PgDn: scroll details or help."),
        Line::from(
            "Devices: t toggles the tree and list views; a temporary allow, b temporary block, Enter/i details.",
        ),
        Line::from(
            "Devices tree: Left/Right collapse/expand or parent/child, Space fold, a/b device actions, Enter/i details.",
        ),
        Line::from("Rules: x remove selected rule (only session-provenance rules are eligible)."),
        Line::from("v: toggle temporary sensitive-data reveal (resets on tab change)."),
        Line::from("Place column: E external | I internal | R root hub | ? unknown."),
        Line::from(
            "Devices: f filter modal, o toggle E/I order, c cycle Auto/Compact/Wide columns.",
        ),
        Line::from(
            "Events: f filter by kind, target, device presence and rule presence. Rules: f filter by target, persistence, provenance and parse status.",
        ),
        Line::from("h: review mutation hold. ?: help."),
        Line::from(
            "Slash (/): search Devices, Events, Rules and Diagnostics. Esc clears an active search.",
        ),
        Line::from(
            "Confirmation: Cancel/Close is focused first; arrows or Tab/Shift+Tab move focus; Enter activates; Esc cancels.",
        ),
        Line::from(
            "Blocking a hub can disconnect downstream devices; actions apply to the selected USB device only and are not recursive.",
        ),
        Line::from(
            "Interfaces are part of their USB device and have no independent USBGuard action.",
        ),
        Line::from(
            "Device metadata is read-only (USBGuard D-Bus plus verified sysfs); serials, hashes and raw rules are masked until v.",
        ),
        Line::from(
            "Colors follow terminal defaults and honor NO_COLOR; no key action depends on color.",
        ),
        Line::from(
            "Authorization uses external Polkit agents; on TTY/SSH without an agent, run pkttyagent for this process.",
        ),
        Line::from("Rule removal also requires typing the exact rule ID before Confirm."),
        Line::from("Permanent device actions are disabled because persistence cannot be verified."),
        Line::from(
            "Shift+A or Shift+B opens the manual permanent-policy warning and exact USBGuard CLI command; it never sends a mutation.",
        ),
        Line::from("All mutations flow through the engine, guard, preflight and reconciliation."),
    ]
}

pub(super) fn heading(text: String) -> Line<'static> {
    Line::from(Span::styled(
        text,
        Style::new().add_modifier(Modifier::BOLD),
    ))
}

pub(super) fn field<'a>(label: &'a str, value: impl Into<String>) -> Line<'a> {
    Line::from(vec![
        Span::styled(
            format!("{label}: "),
            Style::new().add_modifier(Modifier::DIM),
        ),
        Span::raw(value.into()),
    ])
}

pub(super) fn button(focused: bool, label: &str, theme: Theme) -> Span<'static> {
    if focused {
        Span::styled(format!("> [ {label} ]"), theme.focus())
    } else {
        Span::raw(format!("  {label}  "))
    }
}

pub(super) fn secret_text(value: Option<&str>, reveal: bool) -> String {
    match value {
        Some("") => "empty".to_owned(),
        Some(secret) if reveal => sanitize(secret, 120),
        Some(_) => MASK.to_owned(),
        None => "not provided".to_owned(),
    }
}
