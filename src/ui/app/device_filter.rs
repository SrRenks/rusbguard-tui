//! Devices filters, sorting and column preset actions.

use std::cmp::Ordering;

use crate::domain::device::{AuthorizationTarget, DeviceRecord};
use crate::domain::topology::TopologyNode;
use crate::ui::filter::{
    ColumnPreset, DeviceColumns, DeviceFilterModal, DeviceFilterState, DeviceSort, PlacementOrder,
    SortDirection, placement_rank,
};
use crate::ui::modal::Modal;
use crate::ui::views::{reject_note, target_text};

use super::App;

impl App {
    pub fn device_filter(&self) -> &DeviceFilterState {
        &self.device_filter
    }

    pub fn device_filters_active(&self) -> bool {
        self.device_filter.filters_active()
    }

    pub fn device_filtering_active(&self) -> bool {
        self.search_active() || self.device_filters_active()
    }

    pub fn device_filter_summary(&self) -> Option<String> {
        self.device_filter.summary()
    }

    pub fn device_columns(&self, width: u16) -> DeviceColumns {
        DeviceColumns::for_width(self.device_filter.columns, width)
    }

    pub fn open_device_filter(&mut self) {
        self.modal = Some(Modal::DeviceFilter(DeviceFilterModal::new(
            self.device_filter,
        )));
        self.notice = None;
    }

    pub fn set_device_filter(&mut self, filter: DeviceFilterState) {
        self.device_filter = filter;
        self.inspector_scroll = 0;
        self.reconcile_search_selection();
    }

    pub fn clear_device_filters(&mut self) {
        if self.device_filters_active() {
            self.device_filter.clear_filters();
            self.inspector_scroll = 0;
            self.reconcile_search_selection();
        }
    }

    pub fn toggle_placement_order(&mut self) {
        self.device_filter.sort = DeviceSort::Placement;
        self.device_filter.placement_order = match self.device_filter.placement_order {
            PlacementOrder::ExternalFirst => PlacementOrder::InternalFirst,
            PlacementOrder::InternalFirst => PlacementOrder::ExternalFirst,
        };
        self.inspector_scroll = 0;
        self.notice = Some(format!(
            "Placement order: {}.",
            self.device_filter.placement_order.label()
        ));
        self.reconcile_search_selection();
    }

    pub fn cycle_column_preset(&mut self) {
        self.device_filter.columns = match self.device_filter.columns {
            ColumnPreset::Auto => ColumnPreset::Compact,
            ColumnPreset::Compact => ColumnPreset::Wide,
            ColumnPreset::Wide => ColumnPreset::Auto,
        };
        self.notice = Some(format!(
            "Device columns: {}.",
            self.device_filter.columns.label()
        ));
    }

    pub fn device_filter_matches(&self, device: &DeviceRecord, filter: &DeviceFilterState) -> bool {
        let placement = self.placement_for_device(device);
        filter_matches(
            device,
            filter,
            (placement.exposure, placement.via_hub_or_dock),
            reject_note(self.state(), device.id),
        )
    }

    pub fn device_visible_matches(&self, device: &DeviceRecord) -> bool {
        self.device_search_matches(device)
            && self.device_filter_matches(device, &self.device_filter)
    }

    pub fn match_count_for_device_filter(&self, filter: &DeviceFilterState) -> usize {
        self.state
            .devices()
            .filter(|device| {
                self.device_search_matches(device) && self.device_filter_matches(device, filter)
            })
            .count()
    }

    pub fn topology_node_matches_visible_filters(&self, node: &TopologyNode) -> bool {
        if let Some(device) = node
            .device_id
            .and_then(|device_id| self.state.device(device_id))
        {
            return self.device_visible_matches(device);
        }
        if self.device_filters_active() {
            return false;
        }
        self.topology_node_search_matches(node)
    }

    pub(super) fn sort_visible_devices(&self, devices: &mut Vec<&DeviceRecord>) {
        let filter = &self.device_filter;
        devices.sort_by(|left, right| {
            compare_devices(left, right, filter, &|device| {
                let placement = self.placement_for_device(device);
                (placement.exposure, placement.via_hub_or_dock)
            })
        });
    }

    pub fn sort_topology_nodes(&self, nodes: &mut [&TopologyNode]) {
        let filter = &self.device_filter;
        nodes.sort_by(|left, right| self.compare_topology_nodes(left, right, filter));
    }

    fn compare_topology_nodes(
        &self,
        left: &TopologyNode,
        right: &TopologyNode,
        filter: &DeviceFilterState,
    ) -> Ordering {
        let primary = if filter.sort == DeviceSort::Placement {
            self.node_placement_rank(left, filter.placement_order)
                .cmp(&self.node_placement_rank(right, filter.placement_order))
        } else {
            self.node_sort_text(left, filter.sort)
                .cmp(&self.node_sort_text(right, filter.sort))
        };
        let directed = if filter.sort != DeviceSort::Placement
            && filter.direction == SortDirection::Descending
        {
            primary.reverse()
        } else {
            primary
        };
        directed.then_with(|| left.path.cmp(&right.path))
    }

    fn node_placement_rank(&self, node: &TopologyNode, order: PlacementOrder) -> u8 {
        let own = node
            .device_id
            .and_then(|device_id| self.state.device(device_id))
            .map(|device| {
                let placement = self.placement_for_device(device);
                placement_rank(placement.exposure, placement.via_hub_or_dock, order)
            })
            .unwrap_or_else(|| if node.kind.is_hub() { 3 } else { 2 });
        node.children
            .iter()
            .filter(|child| !self.device_filtering_active() || self.subtree_matches_visible(child))
            .map(|child| self.node_placement_rank(child, order))
            .min()
            .map_or(own, |child_rank| own.min(child_rank))
    }

    fn node_sort_text(&self, node: &TopologyNode, sort: DeviceSort) -> String {
        match sort {
            DeviceSort::Placement => node.path.clone(),
            DeviceSort::Id => node
                .device_id
                .map(|device_id| format!("{:010}", device_id.get()))
                .unwrap_or_else(|| node.path.clone()),
            DeviceSort::Status => target_text(node.target).to_owned(),
            DeviceSort::Device => node.label.to_lowercase(),
            DeviceSort::Port => node.path.clone(),
        }
    }

    fn subtree_matches_visible(&self, node: &TopologyNode) -> bool {
        self.topology_node_matches_visible_filters(node)
            || node
                .children
                .iter()
                .any(|child| self.subtree_matches_visible(child))
    }
}

fn compare_devices(
    left: &DeviceRecord,
    right: &DeviceRecord,
    filter: &DeviceFilterState,
    placement_for: &dyn Fn(&DeviceRecord) -> (crate::domain::placement::PlacementExposure, bool),
) -> Ordering {
    let primary =
        match filter.sort {
            DeviceSort::Placement => {
                let (left_exposure, left_via) = placement_for(left);
                let (right_exposure, right_via) = placement_for(right);
                placement_rank(left_exposure, left_via, filter.placement_order).cmp(
                    &placement_rank(right_exposure, right_via, filter.placement_order),
                )
            }
            DeviceSort::Id => left.id.get().cmp(&right.id.get()),
            DeviceSort::Status => status_rank(left.target).cmp(&status_rank(right.target)),
            DeviceSort::Device => left
                .display_name()
                .to_lowercase()
                .cmp(&right.display_name().to_lowercase()),
            DeviceSort::Port => left
                .fingerprint
                .via_port
                .as_deref()
                .unwrap_or("")
                .cmp(right.fingerprint.via_port.as_deref().unwrap_or("")),
        };
    let directed =
        if filter.sort != DeviceSort::Placement && filter.direction == SortDirection::Descending {
            primary.reverse()
        } else {
            primary
        };
    directed.then_with(|| left.id.get().cmp(&right.id.get()))
}

fn status_rank(target: Option<AuthorizationTarget>) -> u8 {
    match target {
        Some(AuthorizationTarget::Allow) => 0,
        Some(AuthorizationTarget::Block) => 1,
        Some(AuthorizationTarget::Reject) => 2,
        None => 3,
    }
}

fn filter_matches(
    device: &DeviceRecord,
    filter: &DeviceFilterState,
    placement: (crate::domain::placement::PlacementExposure, bool),
    reject_note: &str,
) -> bool {
    filter.placement.matches(placement.0)
        && filter.attachment.matches(placement.1)
        && filter.status.matches(device.target)
        && filter.reject.matches(reject_note)
}
