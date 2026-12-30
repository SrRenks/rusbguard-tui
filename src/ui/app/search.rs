//! Global read-only search filtering across the four tabs.

use crate::domain::device::DeviceRecord;
use crate::domain::rule::RuleRecord;
use crate::domain::state::EventRecord;
use crate::domain::topology::TopologyNode;
use crate::ui::modal::{Modal, SearchModal};
use crate::ui::privacy::{display_text, masked_text};
use crate::ui::text::sanitize;
use crate::ui::views::{reject_note, target_text};

use super::{App, DeviceView, Tab};

pub(super) fn step_index(indices: &[usize], current: usize, delta: isize) -> usize {
    if indices.is_empty() {
        return current;
    }
    match indices.iter().position(|index| *index == current) {
        Some(position) => {
            let next = (position as isize + delta).clamp(0, indices.len() as isize - 1);
            indices[next as usize]
        }
        None if delta >= 0 => indices[0],
        None => indices[indices.len() - 1],
    }
}

impl App {
    pub fn search_query(&self) -> &str {
        &self.search_query
    }

    pub fn search_active(&self) -> bool {
        normalized(self.search_query()).is_some()
    }

    pub fn search_matches(&self, text: &str) -> bool {
        matches_text(normalized(&self.search_query).as_deref(), text)
    }

    pub fn search_editing(&self) -> bool {
        matches!(self.modal, Some(Modal::Search(_)))
    }

    pub fn search_summary(&self) -> String {
        match self.tab {
            Tab::Devices => format!(
                "{}/{} devices",
                self.visible_devices().len(),
                self.state.device_count()
            ),
            Tab::Events => format!(
                "{}/{} events",
                self.visible_event_indices().len(),
                self.state.events().len()
            ),
            Tab::Rules => format!(
                "{}/{} rules",
                self.visible_rule_indices().len(),
                self.state.rules().len()
            ),
            Tab::Diagnostics => "Diagnostics lines".to_owned(),
        }
    }

    pub fn open_search(&mut self) {
        let previous = self.search_query.clone();
        self.modal = Some(Modal::Search(SearchModal::new(previous)));
        self.notice = None;
    }

    pub fn set_search_query(&mut self, query: String) {
        self.search_query = query;
        self.reconcile_search_selection();
    }

    pub fn clear_search(&mut self) {
        if !self.search_query.is_empty() {
            self.search_query.clear();
            self.reconcile_search_selection();
            self.inspector_scroll = 0;
        }
    }

    pub fn visible_device_indices(&self) -> Vec<usize> {
        let visible_ids: Vec<_> = self
            .visible_devices()
            .into_iter()
            .map(|device| device.id)
            .collect();
        let state_ids: Vec<_> = self.state.devices().map(|device| device.id).collect();
        visible_ids
            .into_iter()
            .filter_map(|id| state_ids.iter().position(|candidate| *candidate == id))
            .collect()
    }

    pub fn visible_devices(&self) -> Vec<&DeviceRecord> {
        let mut devices: Vec<&DeviceRecord> = self
            .state
            .devices()
            .filter(|device| self.device_visible_matches(device))
            .collect();
        self.sort_visible_devices(&mut devices);
        devices
    }

    pub(super) fn device_search_matches(&self, device: &DeviceRecord) -> bool {
        let query = normalized(&self.search_query);
        matches_query(query.as_deref(), &self.device_fields(device))
    }

    pub fn selected_visible_device_index(&self) -> Option<usize> {
        let selected_id = self.state.devices().nth(self.device_selected)?.id;
        self.visible_devices()
            .iter()
            .position(|device| device.id == selected_id)
    }

    pub fn visible_event_indices(&self) -> Vec<usize> {
        let mut result = Vec::new();
        for (index, event) in self.state.events().iter().enumerate() {
            if self.event_search_matches(event) && self.event_filter_matches(event) {
                result.push(index);
            }
        }
        result
    }

    pub fn visible_events(&self) -> Vec<&EventRecord> {
        self.state
            .events()
            .iter()
            .filter(|event| self.event_search_matches(event) && self.event_filter_matches(event))
            .collect()
    }

    pub(super) fn event_search_matches(&self, event: &EventRecord) -> bool {
        let query = normalized(&self.search_query);
        let reveal = self.reveal_sensitive;
        matches_query(query.as_deref(), &event_fields(event, reveal))
    }

    pub fn selected_event_sequence(&self) -> Option<u64> {
        self.state
            .events()
            .get(self.event_selected)
            .map(|event| event.sequence)
    }

    pub fn visible_rule_indices(&self) -> Vec<usize> {
        let mut result = Vec::new();
        for (index, rule) in self.state.rules().iter().enumerate() {
            if self.rule_search_matches(rule) && self.rule_filter_matches(rule) {
                result.push(index);
            }
        }
        result
    }

    pub fn visible_rules(&self) -> Vec<&RuleRecord> {
        self.state
            .rules()
            .iter()
            .filter(|rule| self.rule_search_matches(rule) && self.rule_filter_matches(rule))
            .collect()
    }

    pub(super) fn rule_search_matches(&self, rule: &RuleRecord) -> bool {
        let query = normalized(&self.search_query);
        let reveal = self.reveal_sensitive;
        matches_query(query.as_deref(), &rule_fields(rule, reveal))
    }

    pub fn selected_visible_rule_index(&self) -> Option<usize> {
        let selected = self.state.rules().get(self.rule_selected)?;
        self.visible_rules()
            .iter()
            .position(|rule| rule.id == selected.id)
    }

    pub fn topology_node_search_matches(&self, node: &TopologyNode) -> bool {
        let Some(query) = normalized(&self.search_query) else {
            return true;
        };
        let mut fields = vec![
            node.label.clone(),
            node.path.clone(),
            node.kind.label().to_owned(),
            node.port.clone().unwrap_or_default(),
            node.vid_pid.clone().unwrap_or_default(),
            node.note.clone().unwrap_or_default(),
        ];
        if let Some(device_id) = node.device_id
            && let Some(device) = self.state.device(device_id)
        {
            fields.extend(self.device_fields(device));
        }
        fields.iter().any(|field| matches_text(Some(&query), field))
    }

    pub(super) fn reconcile_search_selection(&mut self) {
        let filtering = match self.tab {
            Tab::Devices => self.device_filtering_active(),
            Tab::Events => self.search_active() || self.event_filters_active(),
            Tab::Rules => self.search_active() || self.rule_filters_active(),
            Tab::Diagnostics => self.search_active(),
        };
        if !filtering {
            self.clamp_selection();
            if self.tab == Tab::Devices && self.device_view == DeviceView::Tree {
                self.ensure_topology_selection();
            }
            return;
        }
        match self.tab {
            Tab::Devices if self.device_view == DeviceView::Tree => {
                let paths = self.visible_paths();
                if let Some(selected) = self.topology_selected_node()
                    && paths.iter().any(|path| path == &selected.path)
                    && self.topology_node_matches_visible_filters(selected)
                {
                    return;
                }
                self.topology_selected = paths
                    .iter()
                    .find_map(|path| {
                        self.topology
                            .find_node(path)
                            .filter(|node| {
                                node.is_actionable()
                                    && self.topology_node_matches_visible_filters(node)
                            })
                            .map(|_| path.clone())
                    })
                    .or_else(|| {
                        paths.iter().find_map(|path| {
                            self.topology
                                .find_node(path)
                                .filter(|node| node.is_actionable())
                                .map(|_| path.clone())
                        })
                    })
                    .or_else(|| paths.first().cloned());
            }
            Tab::Devices => {
                let visible = self.visible_device_indices();
                if !visible.contains(&self.device_selected) {
                    self.device_selected = visible.first().copied().unwrap_or(0);
                }
            }
            Tab::Events => {
                let visible = self.visible_event_indices();
                if !visible.is_empty() && !visible.contains(&self.event_selected) {
                    self.event_selected = visible.last().copied().unwrap_or(0);
                }
            }
            Tab::Rules => {
                let visible = self.visible_rule_indices();
                if !visible.contains(&self.rule_selected) {
                    self.rule_selected = visible.first().copied().unwrap_or(0);
                }
            }
            Tab::Diagnostics => {}
        }
    }

    fn device_fields(&self, device: &DeviceRecord) -> Vec<String> {
        let placement = self.placement_for_device(device);
        let metadata = device.metadata.as_ref();
        vec![
            device.id.to_string(),
            device.display_name(),
            device.fingerprint.name.clone().unwrap_or_default(),
            device.fingerprint.vid_pid.clone().unwrap_or_default(),
            device.fingerprint.via_port.clone().unwrap_or_default(),
            device.fingerprint.connect_type.clone().unwrap_or_default(),
            target_text(device.target).to_owned(),
            reject_note(self.state(), device.id).to_owned(),
            metadata
                .and_then(|value| value.manufacturer.clone())
                .unwrap_or_default(),
            metadata
                .and_then(|value| value.product.clone())
                .unwrap_or_default(),
            metadata
                .and_then(|value| value.removable.clone())
                .unwrap_or_default(),
            placement.short_label().to_owned(),
            placement.column_symbol().to_owned(),
            placement.summary(),
            placement.evidence(),
        ]
    }
}

fn event_fields(event: &EventRecord, reveal: bool) -> Vec<String> {
    let device = match (event.device_id, &event.device_label) {
        (Some(id), Some(label)) => format!("#{id} {}", display_text(label, 40, reveal)),
        (Some(id), None) => format!("#{id}"),
        (None, _) => "-".to_owned(),
    };
    let detail = event
        .detail
        .as_deref()
        .map(|detail| display_text(detail, 80, reveal))
        .unwrap_or_default();
    vec![
        event.sequence.to_string(),
        event.kind.as_str().to_owned(),
        device,
        event
            .old_target
            .map(|target| target.as_str().to_owned())
            .unwrap_or_default(),
        event
            .new_target
            .map(|target| target.as_str().to_owned())
            .unwrap_or_default(),
        event.rule_id.map(|id| id.to_string()).unwrap_or_default(),
        detail,
    ]
}

fn rule_fields(rule: &RuleRecord, reveal: bool) -> Vec<String> {
    let rule_text = if reveal {
        sanitize(&rule.raw_text, 180)
    } else {
        masked_text(&rule.raw_text, 180)
    };
    let target = rule
        .target
        .map(|target| target.as_str().to_owned())
        .unwrap_or_else(|| "unknown".to_owned());
    let provenance = if rule.is_session_added() {
        "session"
    } else {
        "unknown"
    };
    vec![
        rule.id.to_string(),
        target,
        rule.persistence.as_str().to_owned(),
        provenance.to_owned(),
        rule_text,
    ]
}

fn normalized(query: &str) -> Option<String> {
    let trimmed = query.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_lowercase())
}

fn matches_query(query: Option<&str>, fields: &[String]) -> bool {
    query.is_none_or(|query| fields.iter().any(|field| matches_text(Some(query), field)))
}

fn matches_text(query: Option<&str>, text: &str) -> bool {
    query.is_none_or(|query| text.to_lowercase().contains(query))
}
