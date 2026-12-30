use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::domain::ReadOnlyState;
use crate::domain::action_guard::{DeviceAction, MutationHold, OfferId};
use crate::domain::device::DeviceRecord;
use crate::domain::identity::{DeviceId, RuleId};
use crate::domain::placement::{DevicePlacement, classify_device};
use crate::domain::topology::Topology;
use crate::ui::filter::DeviceFilterState;
use crate::ui::modal::{HelpModal, Modal, PendingQuitModal, PendingQuitReason};
use crate::ui::session::{SessionEnvironment, UsbGuardCli};
use crate::ui::tab_filter::{EventFilterState, RuleFilterState};
use crate::ui::theme::Theme;

pub(crate) const DEVICE_ANIMATION_DURATION: Duration = Duration::from_millis(1800);
const DEVICE_ANIMATION_FRAME: Duration = Duration::from_millis(150);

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
pub enum DeviceView {
    List,
    Tree,
}

impl DeviceView {
    pub const fn label(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Tree => "tree",
        }
    }

    const fn toggled(self) -> Self {
        match self {
            Self::List => Self::Tree,
            Self::Tree => Self::List,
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
    device_view: DeviceView,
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
    discard_next_offer: bool,
    last_context: Option<String>,
    topology: Topology,
    topology_selected: Option<String>,
    topology_collapsed: BTreeSet<String>,
    theme: Theme,
    session: SessionEnvironment,
    usbguard_cli: Option<UsbGuardCli>,
    animations: BTreeMap<DeviceId, Instant>,
    now: Instant,
    search_query: String,
    viewport: Cell<(u16, u16)>,
    device_filter: DeviceFilterState,
    event_filter: EventFilterState,
    rule_filter: RuleFilterState,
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
            device_view: DeviceView::Tree,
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
            discard_next_offer: false,
            last_context: None,
            topology: Topology::default(),
            topology_selected: None,
            topology_collapsed: BTreeSet::new(),
            theme: Theme::from_env(),
            session: SessionEnvironment::detect(),
            usbguard_cli: None,
            animations: BTreeMap::new(),
            now: Instant::now(),
            search_query: String::new(),
            viewport: Cell::new((0, 0)),
            device_filter: DeviceFilterState::default(),
            event_filter: EventFilterState::default(),
            rule_filter: RuleFilterState::default(),
        }
    }

    pub fn with_theme(theme: Theme) -> Self {
        let mut app = Self::new();
        app.theme = theme;
        app
    }

    pub fn with_usbguard_cli(mut self, cli: UsbGuardCli) -> Self {
        self.usbguard_cli = Some(cli);
        self
    }

    pub fn theme(&self) -> Theme {
        self.theme
    }

    pub fn session(&self) -> &SessionEnvironment {
        &self.session
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn set_viewport(&self, width: u16, height: u16) {
        self.viewport.set((width, height));
    }

    pub fn viewport(&self) -> (u16, u16) {
        self.viewport.get()
    }

    pub fn on_resize(&mut self, width: u16, height: u16) {
        self.set_viewport(width, height);
        if let Some(mut modal) = self.modal.take() {
            crate::ui::views::modal::clamp_scroll(&mut modal, self, width, height);
            self.modal = Some(modal);
        }
    }

    pub fn device_view(&self) -> DeviceView {
        self.device_view
    }

    pub fn toggle_device_view(&mut self) {
        self.device_view = self.device_view.toggled();
        self.show_inspector = false;
        self.inspector_scroll = 0;
        match self.device_view {
            DeviceView::Tree => self.sync_tree_selection_to_list_selected(),
            DeviceView::List => self.sync_list_selection_to_tree_selected(),
        }
        self.reconcile_search_selection();
    }

    pub fn state(&self) -> &ReadOnlyState {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut ReadOnlyState {
        &mut self.state
    }

    pub fn placement_for_device(&self, device: &DeviceRecord) -> DevicePlacement {
        let devices: Vec<&DeviceRecord> = self.state.devices().collect();
        classify_device(device, &devices)
    }

    pub fn replace_state(&mut self, state: ReadOnlyState) {
        self.replace_state_at(state, Instant::now());
    }

    pub(crate) fn replace_state_at(&mut self, state: ReadOnlyState, now: Instant) {
        self.now = now;
        let previous_connected = self.state.status() == crate::domain::ConnectionStatus::Connected;
        let previous_generation = self.state.generation();
        let previous_fingerprints: BTreeMap<_, _> = self
            .state
            .devices()
            .map(|device| (device.id, device.fingerprint.clone()))
            .collect();
        let topology_selected = self.topology_selected.clone();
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
        let event_sequence = self.selected_event_sequence();
        self.state = state;
        let devices: Vec<DeviceRecord> = self.state.devices().cloned().collect();
        self.topology = Topology::build(&devices);
        self.reconcile_topology_selection(topology_selected);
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
        if let Some(sequence) = event_sequence
            && let Some(position) = self
                .state
                .events()
                .iter()
                .position(|event| event.sequence == sequence)
        {
            self.event_selected = position;
        } else if !self.state.events().is_empty() {
            self.event_selected = self.state.events().len() - 1;
        }
        let present_devices: BTreeSet<_> = self.state.devices().map(|device| device.id).collect();
        self.animations.retain(|device_id, started| {
            present_devices.contains(device_id)
                && now.saturating_duration_since(*started) < DEVICE_ANIMATION_DURATION
        });
        if previous_connected
            && self.state.status() == crate::domain::ConnectionStatus::Connected
            && previous_generation == self.state.generation()
        {
            let new_devices: Vec<_> = self
                .state
                .devices()
                .filter(|device| {
                    previous_fingerprints
                        .get(&device.id)
                        .is_none_or(|fingerprint| fingerprint != &device.fingerprint)
                })
                .map(|device| device.id)
                .collect();
            for device_id in new_devices {
                self.animations.insert(device_id, now);
            }
        }
        self.clamp_selection();
        self.reconcile_search_selection();
        self.invalidate_offer_if_state_changed();
    }

    pub fn has_active_animation(&self) -> bool {
        !self.animations.is_empty()
    }

    pub fn device_animation_frame(&self, device_id: DeviceId) -> Option<u8> {
        let started = self.animations.get(&device_id)?;
        let elapsed = self.now.saturating_duration_since(*started);
        if elapsed >= DEVICE_ANIMATION_DURATION {
            return None;
        }
        Some((elapsed.as_millis() / DEVICE_ANIMATION_FRAME.as_millis()) as u8)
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

    pub fn hold_pending(&self) -> bool {
        self.hold_pending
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
        self.reconcile_search_selection();
        if tab == Tab::Devices && self.device_view == DeviceView::Tree {
            self.ensure_topology_selection();
        }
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
            Tab::Devices if self.device_view == DeviceView::Tree => self.topology_select_next(),
            Tab::Devices => {
                let visible = self.visible_device_indices();
                self.device_selected = search::step_index(&visible, self.device_selected, 1);
            }
            Tab::Events => {
                let visible: Vec<usize> = self.visible_event_indices().into_iter().rev().collect();
                self.event_selected = search::step_index(&visible, self.event_selected, 1);
            }
            Tab::Rules => {
                let visible = self.visible_rule_indices();
                self.rule_selected = search::step_index(&visible, self.rule_selected, 1);
            }
            Tab::Diagnostics => {}
        }
        self.clamp_selection();
    }

    pub fn select_previous(&mut self) {
        match self.tab {
            Tab::Devices if self.device_view == DeviceView::Tree => self.topology_select_previous(),
            Tab::Devices => {
                let visible = self.visible_device_indices();
                self.device_selected = search::step_index(&visible, self.device_selected, -1);
            }
            Tab::Events => {
                let visible: Vec<usize> = self.visible_event_indices().into_iter().rev().collect();
                self.event_selected = search::step_index(&visible, self.event_selected, -1);
            }
            Tab::Rules => {
                let visible = self.visible_rule_indices();
                self.rule_selected = search::step_index(&visible, self.rule_selected, -1);
            }
            Tab::Diagnostics => {}
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> UiAction {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            if matches!(self.modal, Some(Modal::Offer(_) | Modal::PendingQuit(_))) {
                return keys::handle_modal_key(self, key);
            }
            return self.try_quit();
        }
        if self.modal.is_some() {
            return keys::handle_modal_key(self, key);
        }
        match key.code {
            KeyCode::Char('q') => self.try_quit(),
            KeyCode::Char('?') => {
                self.modal = Some(Modal::Help(HelpModal::new()));
                UiAction::None
            }
            KeyCode::Char('v') => {
                self.toggle_reveal();
                UiAction::None
            }
            KeyCode::Char('/') => {
                self.open_search();
                UiAction::None
            }
            KeyCode::Char('f') if self.tab == Tab::Devices => {
                self.open_device_filter();
                UiAction::None
            }
            KeyCode::Char('f') if self.tab == Tab::Events => {
                self.open_event_filter();
                UiAction::None
            }
            KeyCode::Char('f') if self.tab == Tab::Rules => {
                self.open_rule_filter();
                UiAction::None
            }
            KeyCode::Char('o') if self.tab == Tab::Devices => {
                self.toggle_placement_order();
                UiAction::None
            }
            KeyCode::Char('c') if self.tab == Tab::Devices => {
                self.cycle_column_preset();
                UiAction::None
            }
            KeyCode::Char('i') => {
                self.toggle_details();
                UiAction::None
            }
            KeyCode::Enter if self.tab == Tab::Devices => {
                self.toggle_details();
                UiAction::None
            }
            KeyCode::Char('r') => UiAction::Refresh,
            KeyCode::Char('t') if self.tab == Tab::Devices => {
                self.toggle_device_view();
                UiAction::None
            }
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
            KeyCode::Left if self.tab == Tab::Devices && self.device_view == DeviceView::Tree => {
                self.topology_collapse_or_parent();
                UiAction::None
            }
            KeyCode::Right if self.tab == Tab::Devices && self.device_view == DeviceView::Tree => {
                self.topology_expand_or_child();
                UiAction::None
            }
            KeyCode::Char(' ')
                if self.tab == Tab::Devices && self.device_view == DeviceView::Tree =>
            {
                self.topology_toggle_fold();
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
            KeyCode::Esc if self.search_active() => {
                self.clear_search();
                UiAction::None
            }
            KeyCode::Esc if self.tab == Tab::Devices && self.device_filters_active() => {
                self.clear_device_filters();
                UiAction::None
            }
            KeyCode::Esc if self.tab == Tab::Events && self.event_filters_active() => {
                self.clear_event_filters();
                UiAction::None
            }
            KeyCode::Esc if self.tab == Tab::Rules && self.rule_filters_active() => {
                self.clear_rule_filters();
                UiAction::None
            }
            KeyCode::Esc => {
                self.show_inspector = false;
                self.inspector_scroll = 0;
                UiAction::None
            }
            KeyCode::Char('A') if self.tab == Tab::Devices => {
                self.request_permanent_warning(DeviceAction::Allow)
            }
            KeyCode::Char('B') if self.tab == Tab::Devices => {
                self.request_permanent_warning(DeviceAction::Block)
            }
            KeyCode::Char('a')
                if self.tab == Tab::Devices && key.modifiers.contains(KeyModifiers::SHIFT) =>
            {
                self.request_permanent_warning(DeviceAction::Allow)
            }
            KeyCode::Char('b')
                if self.tab == Tab::Devices && key.modifiers.contains(KeyModifiers::SHIFT) =>
            {
                self.request_permanent_warning(DeviceAction::Block)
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

    pub fn poll_timeouts(&mut self, now: Instant) -> bool {
        self.now = now;
        let had_animations = !self.animations.is_empty();
        self.animations.retain(|_, started| {
            now.saturating_duration_since(*started) < DEVICE_ANIMATION_DURATION
        });
        let animations_changed = had_animations && self.animations.is_empty();
        let expired = match &self.modal {
            Some(Modal::Offer(modal)) => modal.is_expired(now),
            _ => false,
        };
        if expired {
            self.modal = None;
            self.awaiting_offer = false;
            self.notice = Some("Confirmation expired; nothing was sent.".to_owned());
        }
        expired || animations_changed
    }

    /// True when the visible screen contains time-relative text that should
    /// refresh periodically even without input or worker events.
    pub fn needs_periodic_redraw(&self) -> bool {
        match &self.modal {
            Some(Modal::Offer(_) | Modal::Hold(_)) => true,
            Some(Modal::Outcome(_)) => self.hold.is_some(),
            Some(
                Modal::Help(_)
                | Modal::PermanentWarning(_)
                | Modal::Search(_)
                | Modal::DeviceFilter(_)
                | Modal::EventFilter(_)
                | Modal::RuleFilter(_)
                | Modal::PendingQuit(_),
            ) => false,
            None => self.tab == Tab::Diagnostics,
        }
    }

    fn try_quit(&mut self) -> UiAction {
        if self.operation_pending {
            self.modal = Some(Modal::PendingQuit(PendingQuitModal::new(
                PendingQuitReason::Operation,
            )));
            return UiAction::None;
        }
        if self.hold_pending {
            self.modal = Some(Modal::PendingQuit(PendingQuitModal::new(
                PendingQuitReason::HoldPending,
            )));
            return UiAction::None;
        }
        if self.hold.is_some() {
            self.modal = Some(Modal::PendingQuit(PendingQuitModal::new(
                PendingQuitReason::HoldActive,
            )));
            return UiAction::None;
        }
        if self.awaiting_offer {
            self.awaiting_offer = false;
            self.discard_next_offer = true;
            self.notice = Some("Offer request cancelled; nothing was sent.".to_owned());
            return UiAction::None;
        }
        UiAction::Quit
    }

    fn toggle_reveal(&mut self) {
        self.reveal_sensitive = !self.reveal_sensitive;
        self.reconcile_search_selection();
        self.notice = Some(if self.reveal_sensitive {
            "Sensitive values revealed for this view; press v to hide.".to_owned()
        } else {
            "Sensitive values masked.".to_owned()
        });
    }

    fn scroll_inspector(&mut self, delta: i16) {
        if self.tab == Tab::Devices {
            let value = i32::from(self.inspector_scroll) + i32::from(delta);
            self.inspector_scroll = value.clamp(0, 256) as u16;
        }
    }

    fn toggle_details(&mut self) {
        if self.tab == Tab::Devices {
            self.show_inspector = !self.show_inspector;
            self.inspector_scroll = 0;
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

mod actions;
mod device_filter;
mod events;
mod keys;
mod search;
mod tab_filters;
#[cfg(test)]
mod tests;
mod topology;
