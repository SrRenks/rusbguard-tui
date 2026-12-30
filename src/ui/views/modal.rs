use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

use crate::ui::app::App;
use crate::ui::filter::DeviceFilterModal;
use crate::ui::modal::{EventFilterModal, RuleFilterModal};
use crate::ui::modal::{
    HoldModal, Modal, OfferModal, OutcomeModal, PendingQuitFocus, PendingQuitModal,
    PendingQuitReason, PermanentWarningModal,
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
        Modal::Search(_) => {}
        Modal::DeviceFilter(filter) => render_device_filter(frame, app, filter, area),
        Modal::EventFilter(filter) => render_event_filter(frame, app, filter, area),
        Modal::RuleFilter(filter) => render_rule_filter(frame, app, filter, area),
        Modal::PendingQuit(modal) => render_pending_quit(frame, app, modal, area),
    }
}

fn render_pending_quit(frame: &mut Frame, app: &App, modal: &PendingQuitModal, area: Rect) {
    let lines = pending_quit_lines(modal);
    let buttons = vec![
        Line::from(vec![
            button(modal.focus == PendingQuitFocus::Wait, "Wait", app.theme()),
            Span::raw("  "),
            button(
                modal.focus == PendingQuitFocus::QuitAnyway,
                "Quit anyway",
                app.theme(),
            ),
        ]),
        Line::from("Esc/q: wait | Tab/arrows: focus | Enter: activate"),
    ];
    render_panel(frame, area, " Pending operation ", lines, buttons, 0);
}

fn pending_quit_lines(modal: &PendingQuitModal) -> Vec<Line<'static>> {
    match modal.reason {
        PendingQuitReason::Operation => vec![
            heading("Operation pending".to_owned()),
            Line::from("A mutation request was already sent to USBGuard."),
            Line::from("Closing now cannot revert it; the outcome may be unknown."),
            Line::from(
                "Wait for the operation outcome, or quit anyway and reconcile on next start.",
            ),
        ],
        PendingQuitReason::HoldPending => vec![
            heading("Hold state pending".to_owned()),
            Line::from("Mutation hold state is still being delivered."),
            Line::from("Quitting now may leave the hold untracked until the next start."),
        ],
        PendingQuitReason::HoldActive => vec![
            heading("Unresolved mutation hold".to_owned()),
            Line::from("A mutation outcome is unresolved (mutation hold active)."),
            Line::from("Closing now cannot revert it; the next start refreshes USBGuard state."),
            Line::from("Acknowledge the hold when it reconciles, or quit anyway."),
        ],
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
        Line::from("Global"),
        Line::from(
            "  ?: help | q / Ctrl+C: quit or cancel pending offer | Wait/Quit choice for pending auth or hold",
        ),
        Line::from("  r: refresh | h: mutation hold | v: reveal"),
        Line::from(
            "  1-4: Devices/Events/Rules/Diagnostics | Tab / Shift+Tab: next or previous tab",
        ),
        Line::from("  Up/Down or k/j: select | PgUp/PgDn: scroll details, help or modals"),
        Line::from("Devices"),
        Line::from(
            "  t: tree/list | Enter/i: details | a/b: temporary allow/block | Shift+A/B: permanent warning",
        ),
        Line::from("  tree: Left/Right parent/child or fold/unfold | Space: toggle fold"),
        Line::from(
            "  f: filter, sort, order and columns | o: toggle E/I order | c: Auto/Compact/Wide columns",
        ),
        Line::from(
            "  Place: E external (bold green) | I internal (bold magenta) | R root hub | ? unknown",
        ),
        Line::from("Events and Rules"),
        Line::from(
            "  f: Events kind/target/device/rule filters; Rules target/persistence/provenance/parse",
        ),
        Line::from("  x (Rules): remove selected session-added rule"),
        Line::from("Search"),
        Line::from("  /: inline live search bar at the bottom; Enter apply; Esc cancel or clear"),
        Line::from("  Backspace edits; Ctrl+U clears the query; live counts appear in the bar"),
        Line::from(
            "  Ctrl+C during a temporary TTY Polkit prompt cancels authentication and returns",
        ),
        Line::from("Filter modals"),
        Line::from(
            "  Up/Down: row | Left/Right: value | Enter: apply | Esc: cancel | c: clear all",
        ),
        Line::from("Confirmation and warning modals"),
        Line::from(
            "  Cancel/Close focused first; Tab/Shift+Tab/arrows move focus; Enter activates; Esc/q/Ctrl+C cancels",
        ),
        Line::from(
            "  Permanent warning: Esc/Enter back; PgUp/PgDn or Up/Down scroll; never sends a mutation",
        ),
        Line::from("  Rule removal requires typing the exact rule ID before Confirm"),
        Line::from("Safety and metadata"),
        Line::from(
            "  Blocking a hub can disconnect downstream devices; actions apply to the selected USB device only and are not recursive",
        ),
        Line::from(
            "  Temporary actions use explicit confirmation, preflight, reconciliation and outcome-unknown hold",
        ),
        Line::from("  Interfaces share device authorization and have no independent action"),
        Line::from(
            "  Device metadata is read-only; serials, hashes and raw rules are masked until v",
        ),
        Line::from(
            "  Colors follow terminal defaults and honor NO_COLOR; no key action depends on color",
        ),
        Line::from(
            "  Authorization uses external Polkit agents; on TTY/SSH without one, run pkttyagent for this process",
        ),
        Line::from(
            "  Permanent device actions are disabled because persistence cannot be verified (Shift+A/B shows the exact command)",
        ),
        Line::from("  All mutations flow through the engine, guard, preflight and reconciliation"),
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
