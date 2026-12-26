use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::domain::ReadOnlyState;
use crate::domain::action_guard::{DeviceAction, MutationHold, OfferId};
use crate::domain::identity::{DeviceId, RuleId};
use crate::ui::modal::{HoldModal, Modal};
use crate::ui::views::reject_detail;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Devices,
    Events,
    Rules,
    Diagnostics,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Devices, Tab::Events, Tab::Rules, Tab::Diagnostics];

    pub const fn index(self) -> usize {
        match self {
            Tab::Devices => 0,
            Tab::Events => 1,
            Tab::Rules => 2,
            Tab::Diagnostics => 3,
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Tab::Devices => "Devices",
            Tab::Events => "Events",
            Tab::Rules => "Rules",
            Tab::Diagnostics => "Diagnostics",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiAction {
    None,
    Refresh,
    Quit,
    RequestDeviceOffer {
        device_id: DeviceId,
        action: DeviceAction,
    },
    RequestRuleRemovalOffer {
        rule_id: RuleId,
    },
    ConfirmOffer {
        offer_id: OfferId,
    },
    AcknowledgeHold,
}

pub struct App {
    state: ReadOnlyState,
    tab: Tab,
    device_selected: usize,
    event_selected: usize,
    rule_selected: usize,
    inspector_scroll: u16,
    show_inspector: bool,
    reveal_sensitive: bool,
    modal: Option<Modal>,
    hold: Option<MutationHold>,
    notice: Option<String>,
    operation_pending: bool,
    hold_pending: bool,
    awaiting_offer: bool,
    last_context: Option<String>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("App")
            .field("state", &self.state)
            .field("tab", &self.tab)
            .field("modal", &self.modal.as_ref().map(Modal::kind))
            .field("hold_active", &self.hold.is_some())
            .field("reveal_sensitive", &self.reveal_sensitive)
            .field("operation_pending", &self.operation_pending)
            .field("hold_pending", &self.hold_pending)
            .field("awaiting_offer", &self.awaiting_offer)
            .finish()
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    pub fn new() -> Self {
        Self {
            state: ReadOnlyState::default(),
            tab: Tab::Devices,
            device_selected: 0,
            event_selected: 0,
            rule_selected: 0,
            inspector_scroll: 0,
            show_inspector: false,
            reveal_sensitive: false,
            modal: None,
            hold: None,
            notice: None,
            operation_pending: false,
            hold_pending: false,
            awaiting_offer: false,
            last_context: None,
        }
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn state(&self) -> &ReadOnlyState {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut ReadOnlyState {
        &mut self.state
    }

    pub fn replace_state(&mut self, state: ReadOnlyState) {
        let device_id = self
            .state
            .devices()
            .nth(self.device_selected)
            .map(|device| device.id);
        let rule_id = self
            .state
            .rules()
            .get(self.rule_selected)
            .map(|rule| rule.id);
        self.state = state;
        if let Some(id) = device_id
            && let Some(position) = self.state.devices().position(|device| device.id == id)
        {
            self.device_selected = position;
        }
        if let Some(id) = rule_id
            && let Some(position) = self.state.rules().iter().position(|rule| rule.id == id)
        {
            self.rule_selected = position;
        }
        self.clamp_selection();
        self.invalidate_offer_if_state_changed();
    }

    pub fn selected_device(&self) -> usize {
        self.device_selected
    }

    pub fn selected_event(&self) -> usize {
        self.event_selected
    }

    pub fn selected_rule(&self) -> usize {
        self.rule_selected
    }

    pub fn inspector_scroll(&self) -> u16 {
        self.inspector_scroll
    }

    pub fn show_inspector(&self) -> bool {
        self.show_inspector
    }

    pub fn reveal_sensitive(&self) -> bool {
        self.reveal_sensitive
    }

    pub fn modal(&self) -> Option<&Modal> {
        self.modal.as_ref()
    }

    pub fn hold(&self) -> Option<&MutationHold> {
        self.hold.as_ref()
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub fn operation_pending(&self) -> bool {
        self.operation_pending
    }

    pub fn awaiting_offer(&self) -> bool {
        self.awaiting_offer
    }

    pub fn clamp_selection(&mut self) {
        self.device_selected = clamp(self.device_selected, self.state.device_count());
        self.event_selected = clamp(self.event_selected, self.state.events().len());
        self.rule_selected = clamp(self.rule_selected, self.state.rules().len());
    }

    pub fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.reveal_sensitive = false;
        self.inspector_scroll = 0;
        self.show_inspector = false;
        self.notice = None;
        self.clamp_selection();
    }

    pub fn next_tab(&mut self) {
        let next = (self.tab.index() + 1) % Tab::ALL.len();
        self.set_tab(Tab::ALL[next]);
    }

    pub fn previous_tab(&mut self) {
        let next = (self.tab.index() + Tab::ALL.len() - 1) % Tab::ALL.len();
        self.set_tab(Tab::ALL[next]);
    }

    pub fn select_next(&mut self) {
        match self.tab {
            Tab::Devices => self.device_selected = self.device_selected.saturating_add(1),
            Tab::Events => self.event_selected = self.event_selected.saturating_add(1),
            Tab::Rules => self.rule_selected = self.rule_selected.saturating_add(1),
            Tab::Diagnostics => {}
        }
        self.clamp_selection();
    }

    pub fn select_previous(&mut self) {
        match self.tab {
            Tab::Devices => self.device_selected = self.device_selected.saturating_sub(1),
            Tab::Events => self.event_selected = self.event_selected.saturating_sub(1),
            Tab::Rules => self.rule_selected = self.rule_selected.saturating_sub(1),
            Tab::Diagnostics => {}
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> UiAction {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return self.try_quit();
        }
        if self.modal.is_some() {
            return keys::handle_modal_key(self, key);
        }
        match key.code {
            KeyCode::Char('q') => self.try_quit(),
            KeyCode::Char('?') => {
                self.modal = Some(Modal::Help);
                UiAction::None
            }
            KeyCode::Char('v') => {
                self.toggle_reveal();
                UiAction::None
            }
            KeyCode::Char('i') => {
                if self.tab == Tab::Devices {
                    self.show_inspector = !self.show_inspector;
                    self.inspector_scroll = 0;
                }
                UiAction::None
            }
            KeyCode::Char('r') => UiAction::Refresh,
            KeyCode::Char('1') => {
                self.set_tab(Tab::Devices);
                UiAction::None
            }
            KeyCode::Char('2') => {
                self.set_tab(Tab::Events);
                UiAction::None
            }
            KeyCode::Char('3') => {
                self.set_tab(Tab::Rules);
                UiAction::None
            }
            KeyCode::Char('4') => {
                self.set_tab(Tab::Diagnostics);
                UiAction::None
            }
            KeyCode::Tab => {
                self.next_tab();
                UiAction::None
            }
            KeyCode::BackTab => {
                self.previous_tab();
                UiAction::None
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.select_previous();
                UiAction::None
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.select_next();
                UiAction::None
            }
            KeyCode::PageUp => {
                self.scroll_inspector(-5);
                UiAction::None
            }
            KeyCode::PageDown => {
                self.scroll_inspector(5);
                UiAction::None
            }
            KeyCode::Esc => {
                self.show_inspector = false;
                self.inspector_scroll = 0;
                UiAction::None
            }
            KeyCode::Char('a') if self.tab == Tab::Devices => {
                self.request_device_action(DeviceAction::Allow)
            }
            KeyCode::Char('b') if self.tab == Tab::Devices => {
                self.request_device_action(DeviceAction::Block)
            }
            KeyCode::Char('x') if self.tab == Tab::Rules => self.request_rule_removal(),
            KeyCode::Char('h') => {
                self.open_hold_modal();
                UiAction::None
            }
            _ => UiAction::None,
        }
    }

    pub fn poll_timeouts(&mut self, now: Instant) {
        let expired = match &self.modal {
            Some(Modal::Offer(modal)) => modal.is_expired(now),
            _ => false,
        };
        if expired {
            self.modal = None;
            self.awaiting_offer = false;
            self.notice = Some("Confirmation expired; nothing was sent.".to_owned());
        }
    }

    fn try_quit(&mut self) -> UiAction {
        if self.operation_pending {
            self.notice = Some("Mutation in progress; wait for the operation outcome.".to_owned());
            return UiAction::None;
        }
        if self.hold_pending {
            self.notice = Some(
                "Mutation hold state is still being delivered; wait before quitting.".to_owned(),
            );
            return UiAction::None;
        }
        if self.hold.is_some() {
            self.notice = Some("Mutation hold active; acknowledge it before quitting.".to_owned());
            return UiAction::None;
        }
        UiAction::Quit
    }

    fn toggle_reveal(&mut self) {
        self.reveal_sensitive = !self.reveal_sensitive;
        self.notice = Some(if self.reveal_sensitive {
            "Sensitive values revealed for this view; press v to hide.".to_owned()
        } else {
            "Sensitive values masked.".to_owned()
        });
    }

    fn scroll_inspector(&mut self, delta: i16) {
        if self.tab == Tab::Devices {
            let value = i32::from(self.inspector_scroll) + i32::from(delta);
            self.inspector_scroll = value.clamp(0, 64) as u16;
        }
    }

    fn mutation_block_reason(&self) -> Option<String> {
        if self.operation_pending {
            return Some("Action disabled: a mutation is in progress.".to_owned());
        }
        if self.hold_pending {
            return Some(
                "Action disabled: mutation hold state is still being delivered.".to_owned(),
            );
        }
        if let Some(hold) = &self.hold {
            return Some(if hold.is_reconciled() {
                "Action disabled: mutation hold active; acknowledge it with h.".to_owned()
            } else {
                "Action disabled: mutation outcome unknown; waiting for reconciliation.".to_owned()
            });
        }
        if self.awaiting_offer {
            return Some("Action disabled: an offer request is already in progress.".to_owned());
        }
        if !self.state.is_mutation_ready() {
            return Some(
                "Action disabled: connection or read state is not fresh and complete.".to_owned(),
            );
        }
        None
    }

    fn request_device_action(&mut self, action: DeviceAction) -> UiAction {
        if let Some(reason) = self.mutation_block_reason() {
            self.notice = Some(reason);
            return UiAction::None;
        }
        let Some(device) = self.state.devices().nth(self.device_selected) else {
            self.notice = Some("No device selected.".to_owned());
            return UiAction::None;
        };
        if action == DeviceAction::Allow && !self.allow_is_clear(device.id) {
            self.notice = Some(format!(
                "Allow disabled: {}.",
                reject_detail(&self.state, device.id)
            ));
            return UiAction::None;
        }
        self.awaiting_offer = true;
        self.notice = Some("Requesting confirmation offer...".to_owned());
        UiAction::RequestDeviceOffer {
            device_id: device.id,
            action,
        }
    }

    fn allow_is_clear(&self, device_id: DeviceId) -> bool {
        self.state
            .reject_analysis()
            .is_some_and(|analysis| analysis.allows_allow_for_device(device_id))
    }

    fn request_rule_removal(&mut self) -> UiAction {
        if let Some(reason) = self.mutation_block_reason() {
            self.notice = Some(reason);
            return UiAction::None;
        }
        let Some(rule) = self.state.rules().get(self.rule_selected) else {
            self.notice = Some("No policy rule selected.".to_owned());
            return UiAction::None;
        };
        if !rule.is_session_added() {
            self.notice = Some(
                "Rule removal disabled: provenance is unknown for existing daemon rules."
                    .to_owned(),
            );
            return UiAction::None;
        }
        if rule.parse_error.is_some() || rule.selector.is_none() {
            self.notice = Some("Rule removal disabled: the rule cannot be parsed.".to_owned());
            return UiAction::None;
        }
        let rule_id = rule.id;
        self.awaiting_offer = true;
        self.notice = Some("Requesting rule-removal offer...".to_owned());
        UiAction::RequestRuleRemovalOffer { rule_id }
    }

    fn open_hold_modal(&mut self) {
        if self.hold.is_some() {
            self.modal = Some(Modal::Hold(HoldModal::new()));
            self.notice = None;
        } else {
            self.notice = Some("No mutation hold is active.".to_owned());
        }
    }

    fn invalidate_offer_if_state_changed(&mut self) {
        let invalid = match &self.modal {
            Some(Modal::Offer(modal)) => {
                self.state.generation() != modal.view.connection_generation
                    || self.state.snapshot_revision() != modal.view.snapshot_revision
                    || !self.state.is_mutation_ready()
            }
            _ => false,
        };
        if invalid {
            self.modal = None;
            self.awaiting_offer = false;
            self.notice =
                Some("Confirmation invalidated by state change; nothing was sent.".to_owned());
        } else if self.awaiting_offer
            && self.state.status() != crate::domain::ConnectionStatus::Connected
        {
            self.awaiting_offer = false;
            self.notice = Some("Offer request interrupted by connection change.".to_owned());
        }
    }
}

fn clamp(index: usize, len: usize) -> usize {
    if len == 0 { 0 } else { index.min(len - 1) }
}

mod events;
mod keys;
#[cfg(test)]
mod tests;
