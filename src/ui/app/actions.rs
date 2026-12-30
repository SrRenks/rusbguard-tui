use crate::domain::action_guard::DeviceAction;
use crate::domain::identity::DeviceId;
use crate::ui::modal::{HoldModal, Modal, PermanentWarningModal};
use crate::ui::session::UsbGuardCli;
use crate::ui::views::reject_detail;

use super::{App, DeviceView, Tab, UiAction};

impl App {
    pub(super) fn mutation_block_reason(&self) -> Option<String> {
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

    pub(super) fn request_device_action(&mut self, action: DeviceAction) -> UiAction {
        if let Some(reason) = self.mutation_block_reason() {
            self.notice = Some(reason);
            return UiAction::None;
        }
        let Some(device_id) = self.selected_action_device_id() else {
            return UiAction::None;
        };
        let Some(device) = self.state.device(device_id) else {
            self.notice = Some("Selected device is no longer present.".to_owned());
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

    fn selected_action_device_id(&mut self) -> Option<DeviceId> {
        if self.device_filtering_active()
            && match self.tab {
                Tab::Devices if self.device_view == DeviceView::Tree => {
                    self.visible_paths().is_empty()
                }
                Tab::Devices => self.visible_device_indices().is_empty(),
                _ => false,
            }
        {
            let message = if self.search_active() {
                "No device matches search."
            } else {
                "No device matches the active filter."
            };
            self.notice = Some(message.to_owned());
            return None;
        }
        match self.tab {
            Tab::Devices if self.device_view == DeviceView::Tree => {
                self.selected_topology_action_device_id()
            }
            Tab::Devices => match self.state.devices().nth(self.device_selected) {
                Some(device) => Some(device.id),
                None => {
                    self.notice = Some("No device selected.".to_owned());
                    None
                }
            },
            _ => {
                self.notice = Some("No device selected.".to_owned());
                None
            }
        }
    }

    fn selected_topology_action_device_id(&mut self) -> Option<DeviceId> {
        let node = self.topology_selected_node().cloned();
        if let Some(node) = &node
            && self.device_filtering_active()
            && !self.topology_node_matches_visible_filters(node)
        {
            self.notice = Some(
                "Selected topology row is context only; clear filters or select a matching device."
                    .to_owned(),
            );
            return None;
        }
        match node.as_ref() {
            Some(node) if node.is_actionable() => node.device_id,
            Some(_) => {
                self.notice = Some(
                    "Selected topology entry is not a USBGuard device; no action is available."
                        .to_owned(),
                );
                None
            }
            None => {
                self.notice = Some("No topology entry selected.".to_owned());
                None
            }
        }
    }

    fn allow_is_clear(&self, device_id: DeviceId) -> bool {
        self.state
            .reject_analysis()
            .is_some_and(|analysis| analysis.allows_allow_for_device(device_id))
    }

    pub(super) fn request_rule_removal(&mut self) -> UiAction {
        if let Some(reason) = self.mutation_block_reason() {
            self.notice = Some(reason);
            return UiAction::None;
        }
        if (self.search_active() || self.rule_filters_active()) && self.visible_rules().is_empty() {
            let message = if self.search_active() {
                "No rule matches search."
            } else {
                "No rule matches the active filter."
            };
            self.notice = Some(message.to_owned());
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

    pub(super) fn request_permanent_warning(&mut self, action: DeviceAction) -> UiAction {
        if !matches!(action, DeviceAction::Allow | DeviceAction::Block) {
            return UiAction::None;
        }
        let Some(device_id) = self.selected_action_device_id() else {
            return UiAction::None;
        };
        let Some(device) = self.state.device(device_id).cloned() else {
            self.notice = Some("Selected device is no longer present.".to_owned());
            return UiAction::None;
        };
        let cli = self
            .usbguard_cli
            .get_or_insert_with(UsbGuardCli::detect)
            .clone();
        self.modal = Some(Modal::PermanentWarning(PermanentWarningModal::new(
            &device, action, cli,
        )));
        self.notice = None;
        UiAction::None
    }

    pub(super) fn open_hold_modal(&mut self) {
        if self.hold.is_some() {
            self.modal = Some(Modal::Hold(HoldModal::new()));
            self.notice = None;
        } else {
            self.notice = Some("No mutation hold is active.".to_owned());
        }
    }
}
