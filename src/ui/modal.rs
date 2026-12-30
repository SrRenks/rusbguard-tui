use std::time::Instant;

use crate::domain::action_guard::DeviceAction;
use crate::domain::action_guard::MutationHold;
use crate::domain::device::{AuthorizationTarget, DeviceRecord};
use crate::domain::engine::{EngineError, OfferSubject, OfferView, OperationReport};
use crate::domain::identity::DeviceId;
use crate::domain::state::ReadOnlyState;
use crate::ui::filter::DeviceFilterModal;
use crate::ui::session::UsbGuardCli;
use crate::ui::tab_filter::{EventFilterState, RuleFilterState};
use crate::ui::text::sanitize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferFocus {
    Cancel,
    RuleId,
    Confirm,
}

pub struct OfferModal {
    pub view: OfferView,
    pub focus: OfferFocus,
    pub rule_input: String,
    pub scroll: u16,
    pub received_at: Instant,
}

impl std::fmt::Debug for OfferModal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OfferModal")
            .field("offer_id", &self.view.offer.id().get())
            .field("kind", &self.view.offer.kind())
            .field("focus", &self.focus)
            .field("scroll", &self.scroll)
            .finish()
    }
}

impl OfferModal {
    pub fn new(view: OfferView) -> Self {
        Self {
            view,
            focus: OfferFocus::Cancel,
            rule_input: String::new(),
            scroll: 0,
            received_at: Instant::now(),
        }
    }

    pub fn is_rule_removal(&self) -> bool {
        matches!(self.view.subject, OfferSubject::RuleRemoval { .. })
    }

    pub fn rule_id(&self) -> Option<String> {
        match &self.view.subject {
            OfferSubject::RuleRemoval { rule_id, .. } => Some(rule_id.to_string()),
            OfferSubject::Device { .. } => None,
        }
    }

    pub fn rule_id_matches(&self) -> bool {
        self.rule_id()
            .is_some_and(|rule_id| self.rule_input == rule_id)
    }

    pub fn confirm_enabled(&self) -> bool {
        !self.is_rule_removal() || self.rule_id_matches()
    }

    pub fn is_expired(&self, now: Instant) -> bool {
        now >= self.view.offer.expires_at()
    }

    pub fn remaining_seconds(&self, now: Instant) -> u64 {
        self.view
            .offer
            .expires_at()
            .saturating_duration_since(now)
            .as_secs()
    }

    pub fn cycle_focus(&mut self, reverse: bool) {
        if self.is_rule_removal() {
            self.focus = match (self.focus, reverse) {
                (OfferFocus::Cancel, false) => OfferFocus::RuleId,
                (OfferFocus::RuleId, false) => OfferFocus::Confirm,
                (OfferFocus::Confirm, false) => OfferFocus::Cancel,
                (OfferFocus::Cancel, true) => OfferFocus::Confirm,
                (OfferFocus::RuleId, true) => OfferFocus::Cancel,
                (OfferFocus::Confirm, true) => OfferFocus::RuleId,
            };
        } else {
            self.focus = match self.focus {
                OfferFocus::Cancel => OfferFocus::Confirm,
                OfferFocus::Confirm | OfferFocus::RuleId => OfferFocus::Cancel,
            };
        }
    }

    pub fn push_rule_digit(&mut self, character: char) {
        if self.focus == OfferFocus::RuleId
            && character.is_ascii_digit()
            && self.rule_input.len() < 10
        {
            self.rule_input.push(character);
        }
    }

    pub fn backspace_rule_digit(&mut self) {
        if self.focus == OfferFocus::RuleId {
            self.rule_input.pop();
        }
    }

    pub fn scroll_by(&mut self, delta: i16) {
        self.scroll = adjust_scroll(self.scroll, delta);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutcomeFocus {
    Close,
    Acknowledge,
}

pub struct OutcomeModal {
    pub result: Result<OperationReport, EngineError>,
    pub context: Option<String>,
    pub focus: OutcomeFocus,
    pub scroll: u16,
}

impl std::fmt::Debug for OutcomeModal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OutcomeModal")
            .field(
                "result",
                &self
                    .result
                    .as_ref()
                    .map(|report| report.outcome)
                    .map_err(|_| "error"),
            )
            .field("focus", &self.focus)
            .field("scroll", &self.scroll)
            .finish()
    }
}

impl OutcomeModal {
    pub fn new(result: Result<OperationReport, EngineError>, context: Option<String>) -> Self {
        Self {
            result,
            context,
            focus: OutcomeFocus::Close,
            scroll: 0,
        }
    }

    pub fn can_acknowledge(&self, hold: Option<&MutationHold>) -> bool {
        self.result.is_ok() && hold.is_some_and(MutationHold::is_reconciled)
    }

    pub fn cycle_focus(&mut self, hold: Option<&MutationHold>, reverse: bool) {
        if !self.can_acknowledge(hold) {
            self.focus = OutcomeFocus::Close;
            return;
        }
        self.focus = match (self.focus, reverse) {
            (OutcomeFocus::Close, false) => OutcomeFocus::Acknowledge,
            (OutcomeFocus::Acknowledge, false) => OutcomeFocus::Close,
            (OutcomeFocus::Close, true) => OutcomeFocus::Acknowledge,
            (OutcomeFocus::Acknowledge, true) => OutcomeFocus::Close,
        };
    }

    pub fn scroll_by(&mut self, delta: i16) {
        self.scroll = adjust_scroll(self.scroll, delta);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldFocus {
    Close,
    Acknowledge,
}

#[derive(Debug)]
pub struct HoldModal {
    pub focus: HoldFocus,
    pub scroll: u16,
}

impl HoldModal {
    pub fn new() -> Self {
        Self {
            focus: HoldFocus::Close,
            scroll: 0,
        }
    }

    pub fn cycle_focus(&mut self, reconciled: bool, reverse: bool) {
        if !reconciled {
            self.focus = HoldFocus::Close;
            return;
        }
        self.focus = match (self.focus, reverse) {
            (HoldFocus::Close, false) => HoldFocus::Acknowledge,
            (HoldFocus::Acknowledge, false) => HoldFocus::Close,
            (HoldFocus::Close, true) => HoldFocus::Acknowledge,
            (HoldFocus::Acknowledge, true) => HoldFocus::Close,
        };
    }

    pub fn scroll_by(&mut self, delta: i16) {
        self.scroll = adjust_scroll(self.scroll, delta);
    }
}

impl Default for HoldModal {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug)]
pub enum Modal {
    Offer(OfferModal),
    Outcome(OutcomeModal),
    Hold(HoldModal),
    Help(HelpModal),
    PermanentWarning(PermanentWarningModal),
    Search(SearchModal),
    DeviceFilter(DeviceFilterModal),
    EventFilter(EventFilterModal),
    RuleFilter(RuleFilterModal),
    PendingQuit(PendingQuitModal),
}

#[derive(Debug, Default)]
pub struct HelpModal {
    pub scroll: u16,
}

#[derive(Debug)]
pub struct SearchModal {
    pub previous: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingQuitReason {
    Operation,
    HoldPending,
    HoldActive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingQuitFocus {
    Wait,
    QuitAnyway,
}

#[derive(Debug)]
pub struct PendingQuitModal {
    pub reason: PendingQuitReason,
    pub focus: PendingQuitFocus,
}

impl PendingQuitModal {
    pub fn new(reason: PendingQuitReason) -> Self {
        Self {
            reason,
            focus: PendingQuitFocus::Wait,
        }
    }

    pub fn cycle_focus(&mut self) {
        self.focus = match self.focus {
            PendingQuitFocus::Wait => PendingQuitFocus::QuitAnyway,
            PendingQuitFocus::QuitAnyway => PendingQuitFocus::Wait,
        };
    }
}

#[derive(Debug)]
pub struct EventFilterModal {
    pub draft: EventFilterState,
    pub row: usize,
}

impl EventFilterModal {
    pub fn new(draft: EventFilterState) -> Self {
        Self { draft, row: 0 }
    }

    pub fn move_row(&mut self, delta: isize) {
        self.row = (self.row as isize + delta).rem_euclid(EventFilterState::ROWS as isize) as usize;
    }

    pub fn cycle_value(&mut self, delta: isize) {
        self.draft.cycle_row(self.row, delta);
    }

    pub fn clear(&mut self) {
        self.draft.clear_all();
    }
}

#[derive(Debug)]
pub struct RuleFilterModal {
    pub draft: RuleFilterState,
    pub row: usize,
}

impl RuleFilterModal {
    pub fn new(draft: RuleFilterState) -> Self {
        Self { draft, row: 0 }
    }

    pub fn move_row(&mut self, delta: isize) {
        self.row = (self.row as isize + delta).rem_euclid(RuleFilterState::ROWS as isize) as usize;
    }

    pub fn cycle_value(&mut self, delta: isize) {
        self.draft.cycle_row(self.row, delta);
    }

    pub fn clear(&mut self) {
        self.draft.clear_all();
    }
}

impl SearchModal {
    pub fn new(previous: impl Into<String>) -> Self {
        Self {
            previous: previous.into(),
        }
    }
}

#[derive(Debug)]
pub struct PermanentWarningModal {
    pub device_id: DeviceId,
    pub action: DeviceAction,
    pub device_label: String,
    pub vid_pid: Option<String>,
    pub current_target: Option<AuthorizationTarget>,
    pub cli: UsbGuardCli,
    pub command: Option<String>,
    pub scroll: u16,
}

impl PermanentWarningModal {
    pub fn new(device: &DeviceRecord, action: DeviceAction, cli: UsbGuardCli) -> Self {
        let command_name = match action {
            DeviceAction::Allow => Some("allow-device"),
            DeviceAction::Block => Some("block-device"),
            DeviceAction::Reject => None,
        };
        let command = if cli.is_verified() {
            command_name.map(|name| format!("usbguard {name} -p {}", device.id.get()))
        } else {
            None
        };
        Self {
            device_id: device.id,
            action,
            device_label: device.display_label(),
            vid_pid: device.fingerprint.vid_pid.clone(),
            current_target: device.target,
            cli,
            command,
            scroll: 0,
        }
    }

    pub fn scroll_by(&mut self, delta: i16) {
        self.scroll = adjust_scroll(self.scroll, delta);
    }
}

impl HelpModal {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn scroll_by(&mut self, delta: i16) {
        self.scroll = adjust_scroll(self.scroll, delta);
    }
}

impl Modal {
    pub fn kind(&self) -> &'static str {
        match self {
            Modal::Offer(_) => "offer",
            Modal::Outcome(_) => "outcome",
            Modal::Hold(_) => "hold",
            Modal::Help(_) => "help",
            Modal::PermanentWarning(_) => "permanent_warning",
            Modal::Search(_) => "search",
            Modal::DeviceFilter(_) => "device_filter",
            Modal::EventFilter(_) => "event_filter",
            Modal::RuleFilter(_) => "rule_filter",
            Modal::PendingQuit(_) => "pending_quit",
        }
    }

    pub fn scroll_by(&mut self, delta: i16) {
        match self {
            Modal::Offer(modal) => modal.scroll_by(delta),
            Modal::Outcome(modal) => modal.scroll_by(delta),
            Modal::Hold(modal) => modal.scroll_by(delta),
            Modal::Help(modal) => modal.scroll_by(delta),
            Modal::PermanentWarning(modal) => modal.scroll_by(delta),
            Modal::Search(_) => {}
            Modal::DeviceFilter(_) => {}
            Modal::EventFilter(_) => {}
            Modal::RuleFilter(_) => {}
            Modal::PendingQuit(_) => {}
        }
    }
}

pub fn offer_context(subject: &OfferSubject, state: &ReadOnlyState) -> String {
    match subject {
        OfferSubject::Device {
            device_id,
            display_label,
            action,
            ..
        } => {
            let label = state
                .device(*device_id)
                .map(|device| device.display_label())
                .unwrap_or_else(|| display_label.clone());
            format!(
                "temporary {} on device #{} {}",
                action.as_str(),
                device_id,
                sanitize(&label, 80)
            )
        }
        OfferSubject::RuleRemoval { rule_id, .. } => {
            format!("removal of policy rule #{}", rule_id)
        }
    }
}

fn adjust_scroll(current: u16, delta: i16) -> u16 {
    let value = i32::from(current) + i32::from(delta);
    value.clamp(0, i32::from(u16::MAX)) as u16
}
