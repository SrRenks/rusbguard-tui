use std::collections::BTreeSet;

use crate::domain::topology::{Topology, TopologyNode, VisibleNode, parent_port};

use super::App;

impl App {
    pub fn topology(&self) -> &Topology {
        &self.topology
    }

    pub fn topology_selected_path(&self) -> Option<&str> {
        self.topology_selected.as_deref()
    }

    pub fn topology_selected_node(&self) -> Option<&TopologyNode> {
        self.topology_selected
            .as_deref()
            .and_then(|path| self.topology.find_node(path))
    }

    pub fn topology_collapsed(&self) -> &BTreeSet<String> {
        &self.topology_collapsed
    }

    pub fn topology_visible(&self) -> Vec<VisibleNode<'_>> {
        self.topology.visible_nodes(&self.topology_collapsed)
    }

    pub fn topology_selected_index(&self) -> Option<usize> {
        let selected = self.topology_selected.as_deref()?;
        self.topology_visible()
            .iter()
            .position(|entry| entry.node.path == selected)
    }

    pub fn topology_select_next(&mut self) {
        let visible = self.visible_paths();
        let Some(current) = self.selected_visible_index(&visible) else {
            self.select_first_visible(&visible);
            return;
        };
        if current + 1 < visible.len() {
            self.set_topology_selection(&visible[current + 1]);
        }
    }

    pub fn topology_select_previous(&mut self) {
        let visible = self.visible_paths();
        let Some(current) = self.selected_visible_index(&visible) else {
            self.select_first_visible(&visible);
            return;
        };
        if current > 0 {
            self.set_topology_selection(&visible[current - 1]);
        }
    }

    pub fn topology_expand_or_child(&mut self) {
        let Some(node) = self.topology_selected_node().cloned() else {
            return;
        };
        if !node.has_children() {
            return;
        }
        if self.topology_collapsed.contains(&node.path) {
            self.topology_collapsed.remove(&node.path);
            return;
        }
        if let Some(first_child) = node.children.first() {
            self.set_topology_selection(&first_child.path);
        }
    }

    pub fn topology_collapse_or_parent(&mut self) {
        let Some(node) = self.topology_selected_node().cloned() else {
            return;
        };
        if node.has_children() && !self.topology_collapsed.contains(&node.path) {
            self.topology_collapsed.insert(node.path);
            return;
        }
        if let Some(parent) = parent_port(&node.path)
            && self.topology.find_node(&parent).is_some()
        {
            self.set_topology_selection(&parent);
        }
    }

    pub fn topology_toggle_fold(&mut self) {
        let Some(node) = self.topology_selected_node().cloned() else {
            return;
        };
        if !node.has_children() {
            return;
        }
        if !self.topology_collapsed.remove(&node.path) {
            self.topology_collapsed.insert(node.path);
        }
    }

    pub(super) fn reconcile_topology_selection(&mut self, previous: Option<String>) {
        self.topology_collapsed
            .retain(|path| self.topology.find_node(path).is_some());
        let selected = previous
            .as_deref()
            .filter(|path| self.topology.find_node(path).is_some())
            .map(str::to_owned)
            .or_else(|| self.previous_ancestor(previous.as_deref()))
            .or_else(|| self.first_visible_selection());
        self.topology_selected = selected;
        self.ensure_topology_selection();
    }

    pub(super) fn ensure_topology_selection(&mut self) {
        let visible = self.visible_paths();
        let still_visible = self
            .topology_selected
            .as_deref()
            .is_some_and(|path| visible.iter().any(|candidate| candidate == path));
        if !still_visible {
            self.topology_selected = self.first_visible_selection();
        }
    }

    fn first_visible_selection(&self) -> Option<String> {
        let visible = self.topology_visible();
        visible
            .iter()
            .find(|entry| entry.node.is_actionable())
            .or_else(|| visible.first())
            .map(|entry| entry.node.path.clone())
    }

    pub(super) fn sync_tree_selection_to_list_selected(&mut self) {
        let Some(device_id) = self
            .state
            .devices()
            .nth(self.device_selected)
            .map(|device| device.id)
        else {
            self.ensure_topology_selection();
            return;
        };
        let Some(path) = self
            .topology
            .node_for_device(device_id)
            .map(|node| node.path.clone())
        else {
            self.ensure_topology_selection();
            return;
        };
        let mut current = path.clone();
        while let Some(parent) = parent_port(&current) {
            self.topology_collapsed.remove(&parent);
            current = parent;
        }
        self.topology_selected = Some(path);
        self.ensure_topology_selection();
    }

    pub(super) fn sync_list_selection_to_tree_selected(&mut self) {
        if let Some(device_id) = self
            .topology_selected_node()
            .and_then(|node| node.device_id)
            && let Some(position) = self
                .state
                .devices()
                .position(|device| device.id == device_id)
        {
            self.device_selected = position;
        }
        self.clamp_selection();
    }

    fn previous_ancestor(&self, previous: Option<&str>) -> Option<String> {
        let mut current = previous.and_then(parent_port);
        while let Some(path) = current {
            if self.topology.find_node(&path).is_some() {
                return Some(path);
            }
            current = parent_port(&path);
        }
        None
    }

    fn set_topology_selection(&mut self, path: &str) {
        self.topology_selected = Some(path.to_owned());
        self.inspector_scroll = 0;
        self.notice = None;
    }

    fn visible_paths(&self) -> Vec<String> {
        self.topology_visible()
            .into_iter()
            .map(|entry| entry.node.path.clone())
            .collect()
    }

    fn selected_visible_index(&self, visible: &[String]) -> Option<usize> {
        let selected = self.topology_selected.as_deref()?;
        visible.iter().position(|path| path == selected)
    }

    fn select_first_visible(&mut self, visible: &[String]) {
        if let Some(entry) = visible.first() {
            self.set_topology_selection(entry);
        }
    }
}
