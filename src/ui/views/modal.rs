use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

use crate::ui::app::App;
use crate::ui::filter::DeviceFilterModal;
use crate::ui::modal::{EventFilterModal, RuleFilterModal};
use crate::ui::modal::{
    HelpModal, HoldModal, Modal, OfferModal, OutcomeModal, PendingQuitFocus, PendingQuitModal,
    PendingQuitReason, PermanentWarningModal,
};
use crate::ui::privacy::MASK;
use crate::ui::text::sanitize;
use crate::ui::theme::Theme;
use crate::ui::views::help;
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
        Modal::Help(help) => render_help(frame, app, help, area),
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
        Line::from(if area.width < 52 {
            "Esc/q wait | Tab focus | Enter"
        } else {
            "Esc/q: wait | Tab/arrows: focus | Enter: activate"
        }),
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
    let compact = area.width < 52 || area.height < 14;
    let lines = tab_filter::event_filter_lines(app, modal, compact);
    let footer = tab_filter::filter_footer("Event", compact);
    let title = if compact {
        format!(
            " Filter Events ({}/{}) ",
            app.match_count_for_event_filter(&modal.draft),
            app.state().events().len()
        )
    } else {
        " Filter Events ".to_owned()
    };
    render_panel(frame, area, &title, lines, footer, 0);
}

fn render_rule_filter(frame: &mut Frame, app: &App, modal: &RuleFilterModal, area: Rect) {
    let compact = area.width < 52 || area.height < 14;
    let lines = tab_filter::rule_filter_lines(app, modal, compact);
    let footer = tab_filter::filter_footer("Rule", compact);
    let title = if compact {
        format!(
            " Filter Rules ({}/{}) ",
            app.match_count_for_rule_filter(&modal.draft),
            app.state().rules().len()
        )
    } else {
        " Filter Rules ".to_owned()
    };
    render_panel(frame, area, &title, lines, footer, 0);
}

fn render_device_filter(frame: &mut Frame, app: &App, modal: &DeviceFilterModal, area: Rect) {
    let compact = area.width < 52 || area.height < 14;
    let lines = device_filter::filter_lines(app, modal, compact);
    let footer = device_filter::filter_footer(compact);
    let scroll = if compact {
        let visible = usize::from(area.height.saturating_sub(4));
        let max_scroll = lines.len().saturating_sub(visible);
        modal
            .row
            .saturating_sub(visible / 2)
            .min(max_scroll)
            .min(usize::from(u16::MAX)) as u16
    } else {
        0
    };
    let title = if compact {
        format!(
            " Filter Devices ({}/{}) ",
            app.match_count_for_device_filter(&modal.draft),
            app.state().device_count()
        )
    } else {
        " Filter Devices ".to_owned()
    };
    render_panel(frame, area, &title, lines, footer, scroll);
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

fn render_help(frame: &mut Frame, app: &App, modal: &HelpModal, area: Rect) {
    let content_width = usize::from(area.width.saturating_sub(2));
    let lines = help::help_lines(content_width, app.theme());
    let max_scroll = help::max_scroll(area.width, area.height, app.theme());
    let scroll = modal.scroll.min(max_scroll);
    let footer = vec![Line::from(if area.width < 52 {
        "PgUp/PgDn scroll | Esc/? close"
    } else {
        "PgUp/PgDn or Up/Down: scroll | Esc / Enter / ?: close"
    })];
    render_panel_unwrapped(frame, area, " Keyboard help ", lines, footer, scroll);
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
    let line_count = wrapped_line_count(&lines, chunks[0].width);
    let paragraph = Paragraph::new(lines).wrap(Wrap { trim: true });
    let max_scroll = line_count
        .saturating_sub(usize::from(chunks[0].height))
        .min(usize::from(u16::MAX)) as u16;
    frame.render_widget(paragraph.scroll((scroll.min(max_scroll), 0)), chunks[0]);
    frame.render_widget(Paragraph::new(footer), chunks[1]);
}

fn render_panel_unwrapped(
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
    let line_count = lines.len();
    let paragraph = Paragraph::new(lines);
    let max_scroll = line_count
        .saturating_sub(usize::from(chunks[0].height))
        .min(usize::from(u16::MAX)) as u16;
    frame.render_widget(paragraph.scroll((scroll.min(max_scroll), 0)), chunks[0]);
    frame.render_widget(Paragraph::new(footer), chunks[1]);
}

pub(crate) fn clamp_scroll(modal: &mut Modal, app: &App, width: u16, height: u16) {
    match modal {
        Modal::Help(help_modal) => {
            help_modal.scroll = help_modal
                .scroll
                .min(help::max_scroll(width, height, app.theme()));
        }
        Modal::Offer(offer_modal) => {
            offer_modal.scroll = clamp_wrapped(
                offer_modal.scroll,
                offer::offer_lines(app, offer_modal),
                width,
                height,
            );
        }
        Modal::Outcome(outcome_modal) => {
            outcome_modal.scroll = clamp_wrapped(
                outcome_modal.scroll,
                result::outcome_lines(app, outcome_modal),
                width,
                height,
            );
        }
        Modal::Hold(hold_modal) => {
            hold_modal.scroll =
                clamp_wrapped(hold_modal.scroll, result::hold_lines(app), width, height);
        }
        Modal::PermanentWarning(warning_modal) => {
            warning_modal.scroll = clamp_wrapped(
                warning_modal.scroll,
                permanent::warning_lines(app, warning_modal),
                width,
                height,
            );
        }
        Modal::Search(_)
        | Modal::DeviceFilter(_)
        | Modal::EventFilter(_)
        | Modal::RuleFilter(_)
        | Modal::PendingQuit(_) => {}
    }
}

fn clamp_wrapped(scroll: u16, lines: Vec<Line<'static>>, width: u16, height: u16) -> u16 {
    let inner_width = width.saturating_sub(2);
    let visible_height = usize::from(height.saturating_sub(4));
    let line_count = wrapped_line_count(&lines, inner_width);
    scroll.min(
        line_count
            .saturating_sub(visible_height)
            .min(usize::from(u16::MAX)) as u16,
    )
}

fn wrapped_line_count(lines: &[Line<'static>], width: u16) -> usize {
    let width = usize::from(width).max(1);
    lines
        .iter()
        .map(|line| {
            let text: String = line
                .spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect();
            wrap_text_line_count(&text, width)
        })
        .sum()
}

fn wrap_text_line_count(text: &str, width: usize) -> usize {
    let mut count = 1;
    let mut current = 0usize;
    for word in text.split_whitespace() {
        let word_width = word.chars().count();
        if current == 0 {
            if word_width > width {
                count += word_width.div_ceil(width) - 1;
                current = word_width % width;
                if current == 0 {
                    current = width;
                }
            } else {
                current = word_width;
            }
        } else if current + 1 + word_width <= width {
            current += 1 + word_width;
        } else {
            count += 1;
            if word_width > width {
                count += word_width.div_ceil(width) - 1;
                current = word_width % width;
                if current == 0 {
                    current = width;
                }
            } else {
                current = word_width;
            }
        }
    }
    count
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
