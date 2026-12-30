use crate::domain::action_guard::MutationHold;
use crate::domain::engine::{EngineError, OfferView, OperationReport};
use crate::ui::modal::{Modal, OfferModal, OutcomeModal};
use crate::ui::text::sanitize;

use super::App;

impl App {
    pub fn apply_offer(&mut self, result: Result<OfferView, EngineError>) {
        if self.discard_next_offer {
            self.discard_next_offer = false;
            return;
        }
        self.awaiting_offer = false;
        match result {
            Ok(view) => {
                self.notice = None;
                self.modal = Some(Modal::Offer(OfferModal::new(view)));
            }
            Err(error) => {
                self.notice = Some(format!(
                    "Action unavailable: {}",
                    sanitize(&error.to_string(), 240)
                ));
            }
        }
    }

    pub fn apply_operation(&mut self, result: Result<OperationReport, EngineError>) {
        self.awaiting_offer = false;
        self.discard_next_offer = false;
        self.operation_pending = false;
        self.hold_pending = result.as_ref().is_ok_and(|report| report.hold_active);
        self.notice = None;
        self.modal = Some(Modal::Outcome(OutcomeModal::new(
            result,
            self.last_context.take(),
        )));
    }

    pub fn apply_hold(&mut self, hold: Option<MutationHold>) {
        self.hold_pending = false;
        let was_active = self.hold.is_some();
        self.hold = hold;
        if self.hold.is_none() && matches!(self.modal, Some(Modal::Hold(_))) {
            self.modal = None;
        }
        if self.hold.is_some() && !was_active && self.modal.is_none() {
            self.notice = Some("Mutation hold active; press h to review.".to_owned());
        }
    }

    pub fn apply_hold_ack(&mut self, result: Result<(), EngineError>) {
        match result {
            Ok(()) => {
                self.notice = Some("Mutation hold acknowledged; mutations re-enabled.".to_owned());
                if matches!(self.modal, Some(Modal::Hold(_))) {
                    self.modal = None;
                }
            }
            Err(error) => {
                self.notice = Some(format!(
                    "Could not acknowledge hold: {}",
                    sanitize(&error.to_string(), 240)
                ));
            }
        }
    }

    pub fn worker_stopped(&mut self) {
        if !(self.state.status() == crate::domain::ConnectionStatus::Disconnected
            && self.state.last_error().is_some())
        {
            self.state.set_disconnected("backend worker stopped");
        }
        self.awaiting_offer = false;
        self.discard_next_offer = false;
        self.operation_pending = false;
        self.hold_pending = false;
        self.invalidate_offer_if_state_changed();
        self.notice = Some("Backend worker stopped.".to_owned());
    }

    pub fn command_failed(&mut self, message: impl Into<String>) {
        self.awaiting_offer = false;
        self.discard_next_offer = false;
        self.operation_pending = false;
        self.hold_pending = false;
        self.notice = Some(message.into());
    }

    pub fn set_notice(&mut self, message: impl Into<String>) {
        self.notice = Some(message.into());
    }

    pub fn notify_command_dropped(&mut self, message: impl Into<String>) {
        self.notice = Some(message.into());
    }
}
