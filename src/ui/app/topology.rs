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
        self.visible_paths()
            .iter()
            .position(|path| path == selected)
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
        if !self.search_active() && self.topology_collapsed.contains(&node.path) {
            self.topology_collapsed.remove(&node.path);
            return;
        }
        let visible = self.visible_paths();
        let Some(current) = visible.iter().position(|path| path == &node.path) else {
            return;
        };
        if let Some(next) = visible.get(current + 1)
            && parent_port(next).as_deref() == Some(node.path.as_str())
        {
            self.set_topology_selection(next);
        }
    }

    pub fn topology_collapse_or_parent(&mut self) {
        let Some(node) = self.topology_selected_node().cloned() else {
            return;
        };
        if !self.search_active()
            && node.has_children()
            && !self.topology_collapsed.contains(&node.path)
        {
            self.topology_collapsed.insert(node.path);
            return;
        }
        if let Some(parent) = parent_port(&node.path) {
            let visible = self.visible_paths();
            if visible.iter().any(|path| path == &parent) {
                self.set_topology_selection(&parent);
            }
        }
    }

    pub fn topology_toggle_fold(&mut self) {
        if self.search_active() {
            return;
        }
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
        let visible = self.visible_paths();
        visible
            .iter()
            .find_map(|path| {
                self.topology
                    .find_node(path)
                    .filter(|node| node.is_actionable())
                    .map(|_| path.clone())
            })
            .or_else(|| visible.first().cloned())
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

    pub(super) fn visible_paths(&self) -> Vec<String> {
        if self.search_active() {
            self.topology
                .roots
                .iter()
                .flat_map(|node| self.filtered_paths(node))
                .collect()
        } else {
            self.topology_visible()
                .into_iter()
                .map(|entry| entry.node.path.clone())
                .collect()
        }
    }

    fn filtered_paths(&self, node: &TopologyNode) -> Vec<String> {
        let children: Vec<String> = node
            .children
            .iter()
            .flat_map(|child| self.filtered_paths(child))
            .collect();
        if self.topology_node_search_matches(node) || !children.is_empty() {
            let mut paths = vec![node.path.clone()];
            paths.extend(children);
            paths
        } else {
            Vec::new()
        }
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
