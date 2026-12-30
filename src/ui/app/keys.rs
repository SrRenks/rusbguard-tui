use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::domain::action_guard::MutationHold;
use crate::ui::filter::DeviceFilterModal;
use crate::ui::modal::{EventFilterModal, RuleFilterModal};
use crate::ui::modal::{
    HoldFocus, HoldModal, Modal, OfferFocus, OfferModal, OutcomeFocus, OutcomeModal,
    PendingQuitFocus, PendingQuitModal, PermanentWarningModal, SearchModal, offer_context,
};
use crate::ui::views::help;

use super::{App, UiAction};

pub(super) fn handle_modal_key(app: &mut App, key: KeyEvent) -> UiAction {
    if matches!(app.modal, Some(Modal::Search(_))) {
        let Some(Modal::Search(modal)) = app.modal.take() else {
            return UiAction::None;
        };
        return handle_search_modal(app, modal, key);
    }
    if key.code == KeyCode::Char('v') {
        app.toggle_reveal();
        return UiAction::None;
    }
    let Some(modal) = app.modal.take() else {
        return UiAction::None;
    };
    match modal {
        Modal::Offer(modal) => handle_offer_modal(app, modal, key),
        Modal::Outcome(modal) => handle_outcome_modal(app, modal, key),
        Modal::Hold(modal) => handle_hold_modal(app, modal, key),
        Modal::PermanentWarning(modal) => handle_permanent_warning_modal(app, modal, key),
        Modal::Search(_) => UiAction::None,
        Modal::DeviceFilter(modal) => handle_device_filter_modal(app, modal, key),
        Modal::EventFilter(modal) => handle_event_filter_modal(app, modal, key),
        Modal::RuleFilter(modal) => handle_rule_filter_modal(app, modal, key),
        Modal::PendingQuit(modal) => handle_pending_quit_modal(app, modal, key),
        Modal::Help(mut modal) => match key.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('?') => UiAction::None,
            KeyCode::PageUp | KeyCode::Up | KeyCode::Char('k') => {
                modal.scroll_by(-5);
                clamp_help_scroll(app, &mut modal);
                app.modal = Some(Modal::Help(modal));
                UiAction::None
            }
            KeyCode::PageDown | KeyCode::Down | KeyCode::Char('j') => {
                modal.scroll_by(5);
                clamp_help_scroll(app, &mut modal);
                app.modal = Some(Modal::Help(modal));
                UiAction::None
            }
            _ => {
                app.modal = Some(Modal::Help(modal));
                UiAction::None
            }
        },
    }
}

fn clamp_help_scroll(app: &App, modal: &mut crate::ui::modal::HelpModal) {
    let (width, height) = app.viewport();
    if width > 0 && height > 0 {
        modal.scroll = modal
            .scroll
            .min(help::max_scroll(width, height, app.theme()));
    }
}

fn handle_device_filter_modal(
    app: &mut App,
    mut modal: DeviceFilterModal,
    key: KeyEvent,
) -> UiAction {
    match key.code {
        KeyCode::Esc => UiAction::None,
        KeyCode::Enter => {
            app.set_device_filter(modal.draft);
            UiAction::None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            modal.move_row(-1);
            app.modal = Some(Modal::DeviceFilter(modal));
            UiAction::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            modal.move_row(1);
            app.modal = Some(Modal::DeviceFilter(modal));
            UiAction::None
        }
        KeyCode::Left | KeyCode::Char('h') => {
            modal.cycle_value(-1);
            app.modal = Some(Modal::DeviceFilter(modal));
            UiAction::None
        }
        KeyCode::Right | KeyCode::Char('l') => {
            modal.cycle_value(1);
            app.modal = Some(Modal::DeviceFilter(modal));
            UiAction::None
        }
        KeyCode::Char('c' | 'C') => {
            modal.clear();
            app.modal = Some(Modal::DeviceFilter(modal));
            UiAction::None
        }
        _ => {
            app.modal = Some(Modal::DeviceFilter(modal));
            UiAction::None
        }
    }
}

fn handle_event_filter_modal(
    app: &mut App,
    mut modal: EventFilterModal,
    key: KeyEvent,
) -> UiAction {
    match key.code {
        KeyCode::Esc => UiAction::None,
        KeyCode::Enter => {
            app.set_event_filter(modal.draft);
            UiAction::None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            modal.move_row(-1);
            app.modal = Some(Modal::EventFilter(modal));
            UiAction::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            modal.move_row(1);
            app.modal = Some(Modal::EventFilter(modal));
            UiAction::None
        }
        KeyCode::Left | KeyCode::Char('h') => {
            modal.cycle_value(-1);
            app.modal = Some(Modal::EventFilter(modal));
            UiAction::None
        }
        KeyCode::Right | KeyCode::Char('l') => {
            modal.cycle_value(1);
            app.modal = Some(Modal::EventFilter(modal));
            UiAction::None
        }
        KeyCode::Char('c' | 'C') => {
            modal.clear();
            app.modal = Some(Modal::EventFilter(modal));
            UiAction::None
        }
        _ => {
            app.modal = Some(Modal::EventFilter(modal));
            UiAction::None
        }
    }
}

fn handle_rule_filter_modal(app: &mut App, mut modal: RuleFilterModal, key: KeyEvent) -> UiAction {
    match key.code {
        KeyCode::Esc => UiAction::None,
        KeyCode::Enter => {
            app.set_rule_filter(modal.draft);
            UiAction::None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            modal.move_row(-1);
            app.modal = Some(Modal::RuleFilter(modal));
            UiAction::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            modal.move_row(1);
            app.modal = Some(Modal::RuleFilter(modal));
            UiAction::None
        }
        KeyCode::Left | KeyCode::Char('h') => {
            modal.cycle_value(-1);
            app.modal = Some(Modal::RuleFilter(modal));
            UiAction::None
        }
        KeyCode::Right | KeyCode::Char('l') => {
            modal.cycle_value(1);
            app.modal = Some(Modal::RuleFilter(modal));
            UiAction::None
        }
        KeyCode::Char('c' | 'C') => {
            modal.clear();
            app.modal = Some(Modal::RuleFilter(modal));
            UiAction::None
        }
        _ => {
            app.modal = Some(Modal::RuleFilter(modal));
            UiAction::None
        }
    }
}

fn handle_search_modal(app: &mut App, modal: SearchModal, key: KeyEvent) -> UiAction {
    match key.code {
        KeyCode::Esc => {
            app.set_search_query(modal.previous);
            UiAction::None
        }
        KeyCode::Enter => UiAction::None,
        KeyCode::Backspace => {
            let mut query = app.search_query().to_owned();
            query.pop();
            app.set_search_query(query);
            app.modal = Some(Modal::Search(modal));
            UiAction::None
        }
        KeyCode::Char('u' | 'U') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.set_search_query(String::new());
            app.modal = Some(Modal::Search(modal));
            UiAction::None
        }
        KeyCode::Char(character)
            if !key.modifiers.contains(KeyModifiers::CONTROL)
                && !key.modifiers.contains(KeyModifiers::ALT)
                && !character.is_control() =>
        {
            let mut query = app.search_query().to_owned();
            if query.chars().count() < 120 {
                query.push(character);
            }
            app.set_search_query(query);
            app.modal = Some(Modal::Search(modal));
            UiAction::None
        }
        _ => {
            app.modal = Some(Modal::Search(modal));
            UiAction::None
        }
    }
}

fn handle_permanent_warning_modal(
    app: &mut App,
    mut modal: PermanentWarningModal,
    key: KeyEvent,
) -> UiAction {
    match key.code {
        KeyCode::Esc | KeyCode::Enter => {
            app.notice = Some("Permanent-policy warning closed; nothing was sent.".to_owned());
            UiAction::None
        }
        KeyCode::PageUp | KeyCode::Up | KeyCode::Char('k') => {
            modal.scroll_by(-5);
            app.modal = Some(Modal::PermanentWarning(modal));
            UiAction::None
        }
        KeyCode::PageDown | KeyCode::Down | KeyCode::Char('j') => {
            modal.scroll_by(5);
            app.modal = Some(Modal::PermanentWarning(modal));
            UiAction::None
        }
        _ => {
            app.modal = Some(Modal::PermanentWarning(modal));
            UiAction::None
        }
    }
}

fn handle_offer_modal(app: &mut App, mut modal: OfferModal, key: KeyEvent) -> UiAction {
    if modal.is_expired(Instant::now()) {
        app.awaiting_offer = false;
        app.notice = Some("Confirmation expired; nothing was sent.".to_owned());
        return UiAction::None;
    }
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => {
            app.notice = Some("Cancelled; nothing was sent.".to_owned());
            UiAction::None
        }
        KeyCode::Char('c' | 'C') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.notice = Some("Cancelled; nothing was sent.".to_owned());
            UiAction::None
        }
        KeyCode::Tab => {
            modal.cycle_focus(false);
            app.modal = Some(Modal::Offer(modal));
            UiAction::None
        }
        KeyCode::BackTab => {
            modal.cycle_focus(true);
            app.modal = Some(Modal::Offer(modal));
            UiAction::None
        }
        KeyCode::Left | KeyCode::Up => {
            modal.cycle_focus(true);
            app.modal = Some(Modal::Offer(modal));
            UiAction::None
        }
        KeyCode::Right | KeyCode::Down => {
            modal.cycle_focus(false);
            app.modal = Some(Modal::Offer(modal));
            UiAction::None
        }
        KeyCode::PageUp => {
            modal.scroll_by(-5);
            app.modal = Some(Modal::Offer(modal));
            UiAction::None
        }
        KeyCode::PageDown => {
            modal.scroll_by(5);
            app.modal = Some(Modal::Offer(modal));
            UiAction::None
        }
        KeyCode::Enter => activate_offer(app, modal),
        KeyCode::Char(character) if modal.focus == OfferFocus::RuleId => {
            modal.push_rule_digit(character);
            app.modal = Some(Modal::Offer(modal));
            UiAction::None
        }
        KeyCode::Backspace if modal.focus == OfferFocus::RuleId => {
            modal.backspace_rule_digit();
            app.modal = Some(Modal::Offer(modal));
            UiAction::None
        }
        _ => {
            app.modal = Some(Modal::Offer(modal));
            UiAction::None
        }
    }
}

fn handle_pending_quit_modal(
    app: &mut App,
    mut modal: PendingQuitModal,
    key: KeyEvent,
) -> UiAction {
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => UiAction::None,
        KeyCode::Char('c' | 'C') if key.modifiers.contains(KeyModifiers::CONTROL) => UiAction::None,
        KeyCode::Tab
        | KeyCode::BackTab
        | KeyCode::Left
        | KeyCode::Right
        | KeyCode::Up
        | KeyCode::Down => {
            modal.cycle_focus();
            app.modal = Some(Modal::PendingQuit(modal));
            UiAction::None
        }
        KeyCode::Enter => match modal.focus {
            PendingQuitFocus::Wait => UiAction::None,
            PendingQuitFocus::QuitAnyway => UiAction::Quit,
        },
        _ => {
            app.modal = Some(Modal::PendingQuit(modal));
            UiAction::None
        }
    }
}

fn activate_offer(app: &mut App, mut modal: OfferModal) -> UiAction {
    match modal.focus {
        OfferFocus::Cancel => {
            app.notice = Some("Cancelled; nothing was sent.".to_owned());
            UiAction::None
        }
        OfferFocus::RuleId => {
            if modal.rule_id_matches() {
                modal.focus = OfferFocus::Confirm;
            } else {
                app.notice = Some("Type the exact rule ID before confirming.".to_owned());
            }
            app.modal = Some(Modal::Offer(modal));
            UiAction::None
        }
        OfferFocus::Confirm => {
            if !modal.confirm_enabled() {
                app.notice =
                    Some("Confirm disabled: type the exact rule ID before confirming.".to_owned());
                app.modal = Some(Modal::Offer(modal));
                return UiAction::None;
            }
            let offer_id = modal.view.offer.id();
            app.last_context = Some(offer_context(&modal.view.subject, &app.state));
            app.operation_pending = true;
            app.awaiting_offer = false;
            app.notice = Some(
                "Confirmation sent; waiting for guarded preflight and operation outcome..."
                    .to_owned(),
            );
            UiAction::ConfirmOffer { offer_id }
        }
    }
}

fn handle_outcome_modal(app: &mut App, mut modal: OutcomeModal, key: KeyEvent) -> UiAction {
    match key.code {
        KeyCode::Esc => close_outcome(app),
        KeyCode::Tab => {
            modal.cycle_focus(app.hold.as_ref(), false);
            app.modal = Some(Modal::Outcome(modal));
            UiAction::None
        }
        KeyCode::BackTab => {
            modal.cycle_focus(app.hold.as_ref(), true);
            app.modal = Some(Modal::Outcome(modal));
            UiAction::None
        }
        KeyCode::Left | KeyCode::Up => {
            modal.cycle_focus(app.hold.as_ref(), true);
            app.modal = Some(Modal::Outcome(modal));
            UiAction::None
        }
        KeyCode::Right | KeyCode::Down => {
            modal.cycle_focus(app.hold.as_ref(), false);
            app.modal = Some(Modal::Outcome(modal));
            UiAction::None
        }
        KeyCode::PageUp => {
            modal.scroll_by(-5);
            app.modal = Some(Modal::Outcome(modal));
            UiAction::None
        }
        KeyCode::PageDown => {
            modal.scroll_by(5);
            app.modal = Some(Modal::Outcome(modal));
            UiAction::None
        }
        KeyCode::Enter => match modal.focus {
            OutcomeFocus::Close => close_outcome(app),
            OutcomeFocus::Acknowledge => {
                if modal.can_acknowledge(app.hold.as_ref()) {
                    app.notice = Some("Acknowledging reconciled mutation hold...".to_owned());
                    UiAction::AcknowledgeHold
                } else {
                    app.modal = Some(Modal::Outcome(modal));
                    UiAction::None
                }
            }
        },
        _ => {
            app.modal = Some(Modal::Outcome(modal));
            UiAction::None
        }
    }
}

fn close_outcome(app: &mut App) -> UiAction {
    if app.hold.is_some() {
        app.notice = Some("Mutation hold active; press h to review and acknowledge.".to_owned());
    }
    UiAction::None
}

fn handle_hold_modal(app: &mut App, mut modal: HoldModal, key: KeyEvent) -> UiAction {
    let reconciled = app.hold.as_ref().is_some_and(MutationHold::is_reconciled);
    match key.code {
        KeyCode::Esc => {
            app.notice = Some("Mutation hold remains active; press h to review.".to_owned());
            UiAction::None
        }
        KeyCode::Tab => {
            modal.cycle_focus(reconciled, false);
            app.modal = Some(Modal::Hold(modal));
            UiAction::None
        }
        KeyCode::BackTab => {
            modal.cycle_focus(reconciled, true);
            app.modal = Some(Modal::Hold(modal));
            UiAction::None
        }
        KeyCode::Left | KeyCode::Up => {
            modal.cycle_focus(reconciled, true);
            app.modal = Some(Modal::Hold(modal));
            UiAction::None
        }
        KeyCode::Right | KeyCode::Down => {
            modal.cycle_focus(reconciled, false);
            app.modal = Some(Modal::Hold(modal));
            UiAction::None
        }
        KeyCode::PageUp => {
            modal.scroll_by(-5);
            app.modal = Some(Modal::Hold(modal));
            UiAction::None
        }
        KeyCode::PageDown => {
            modal.scroll_by(5);
            app.modal = Some(Modal::Hold(modal));
            UiAction::None
        }
        KeyCode::Enter => match modal.focus {
            HoldFocus::Close => {
                app.notice = Some("Mutation hold remains active; press h to review.".to_owned());
                UiAction::None
            }
            HoldFocus::Acknowledge => {
                if reconciled {
                    app.notice = Some("Acknowledging reconciled mutation hold...".to_owned());
                    UiAction::AcknowledgeHold
                } else {
                    app.modal = Some(Modal::Hold(modal));
                    app.notice = Some(
                        "Hold cannot be acknowledged until reconciliation completes.".to_owned(),
                    );
                    UiAction::None
                }
            }
        },
        _ => {
            app.modal = Some(Modal::Hold(modal));
            UiAction::None
        }
    }
}
