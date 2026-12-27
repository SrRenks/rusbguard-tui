//! Pure USB topology model derived from USBGuard devices and optional metadata.
//!
//! USBGuard device records are always represented, even when sysfs metadata is
//! missing, mismatched or the `via-port` path cannot be trusted. Paths are only
//! parsed after strict validation; sysfs metadata never authorizes a device.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::device::{AuthorizationTarget, DeviceRecord};
use crate::domain::identity::DeviceId;
use crate::domain::metadata::{DeviceMetadata, InterfaceMetadata};

mod path;
use path::{count_interface_codes, interface_codes, path_cmp};
pub use path::{parent_port, port_label, valid_port_path};

pub const UNPLACED_GROUP_PATH: &str = "~unplaced";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopologyNodeKind {
    RootHub,
    Hub,
    Device,
    Composite,
    Unverified,
}

impl TopologyNodeKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::RootHub => "root hub",
            Self::Hub => "hub",
            Self::Device => "device",
            Self::Composite => "composite device",
            Self::Unverified => "unverified",
        }
    }

    pub const fn is_hub(self) -> bool {
        matches!(self, Self::RootHub | Self::Hub)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopologyOrigin {
    UsbGuard,
    Placeholder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopologyNode {
    pub path: String,
    /// Port number relative to the parent hub, when the path has one.
    pub port: Option<String>,
    pub kind: TopologyNodeKind,
    pub origin: TopologyOrigin,
    pub device_id: Option<DeviceId>,
    pub label: String,
    pub vid_pid: Option<String>,
    pub target: Option<AuthorizationTarget>,
    pub composite: bool,
    pub interface_count: usize,
    pub interfaces: Vec<InterfaceMetadata>,
    pub metadata_available: bool,
    pub note: Option<String>,
    pub children: Vec<TopologyNode>,
}

impl TopologyNode {
    pub fn is_actionable(&self) -> bool {
        self.origin == TopologyOrigin::UsbGuard && self.device_id.is_some()
    }

    pub fn has_children(&self) -> bool {
        !self.children.is_empty()
    }

    pub fn descendant_device_count(&self) -> usize {
        self.children
            .iter()
            .map(|child| usize::from(child.device_id.is_some()) + child.descendant_device_count())
            .sum()
    }

    pub fn descendants(&self) -> Vec<&TopologyNode> {
        let mut result = Vec::new();
        let mut stack: Vec<&TopologyNode> = self.children.iter().rev().collect();
        while let Some(node) = stack.pop() {
            result.push(node);
            stack.extend(node.children.iter().rev());
        }
        result
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Topology {
    pub roots: Vec<TopologyNode>,
}

#[derive(Debug, Clone, Copy)]
pub struct VisibleNode<'a> {
    pub node: &'a TopologyNode,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
}

impl Topology {
    pub fn build(devices: &[DeviceRecord]) -> Self {
        Self {
            roots: build_roots(devices),
        }
    }

    pub fn find_node(&self, path: &str) -> Option<&TopologyNode> {
        let mut stack: Vec<&TopologyNode> = self.roots.iter().rev().collect();
        while let Some(node) = stack.pop() {
            if node.path == path {
                return Some(node);
            }
            stack.extend(node.children.iter().rev());
        }
        None
    }

    pub fn node_for_device(&self, device_id: DeviceId) -> Option<&TopologyNode> {
        let mut stack: Vec<&TopologyNode> = self.roots.iter().rev().collect();
        while let Some(node) = stack.pop() {
            if node.device_id == Some(device_id) {
                return Some(node);
            }
            stack.extend(node.children.iter().rev());
        }
        None
    }

    pub fn visible_nodes(&self, collapsed: &BTreeSet<String>) -> Vec<VisibleNode<'_>> {
        let mut result = Vec::new();
        let mut stack: Vec<(&TopologyNode, usize)> =
            self.roots.iter().rev().map(|node| (node, 0)).collect();
        while let Some((node, depth)) = stack.pop() {
            let has_children = node.has_children();
            let expanded = has_children && !collapsed.contains(&node.path);
            result.push(VisibleNode {
                node,
                depth,
                has_children,
                expanded,
            });
            if expanded {
                for child in node.children.iter().rev() {
                    stack.push((child, depth + 1));
                }
            }
        }
        result
    }

    pub fn breadcrumb(&self, path: &str) -> Vec<&TopologyNode> {
        let mut chain = Vec::new();
        let mut current = Some(path.to_owned());
        while let Some(candidate) = current {
            let Some(node) = self.find_node(&candidate) else {
                break;
            };
            chain.push(node);
            current = parent_port(&candidate);
        }
        chain.reverse();
        chain
    }

    pub fn max_depth(&self) -> usize {
        let mut max = 0;
        let mut stack: Vec<(&TopologyNode, usize)> =
            self.roots.iter().map(|node| (node, 1)).collect();
        while let Some((node, depth)) = stack.pop() {
            max = max.max(depth);
            stack.extend(node.children.iter().map(|child| (child, depth + 1)));
        }
        max
    }

    pub fn all_nodes(&self) -> Vec<&TopologyNode> {
        let mut nodes = Vec::new();
        let mut stack: Vec<&TopologyNode> = self.roots.iter().rev().collect();
        while let Some(node) = stack.pop() {
            nodes.push(node);
            stack.extend(node.children.iter().rev());
        }
        nodes
    }
}

fn build_roots(devices: &[DeviceRecord]) -> Vec<TopologyNode> {
    let mut nodes: BTreeMap<String, TopologyNode> = BTreeMap::new();
    let mut records: BTreeMap<String, &DeviceRecord> = BTreeMap::new();
    let mut unplaced: Vec<TopologyNode> = Vec::new();
    for record in devices {
        let path = record
            .fingerprint
            .via_port
            .as_deref()
            .filter(|value| valid_port_path(value));
        match path {
            None => unplaced.push(unplaced_node(record, "via-port is missing or invalid")),
            Some(path) if nodes.contains_key(path) => {
                unplaced.push(unplaced_node(record, "duplicate via-port path"));
            }
            Some(path) => {
                nodes.insert(path.to_owned(), base_node(record, path));
                records.insert(path.to_owned(), record);
            }
        }
    }
    insert_placeholder_ancestors(&mut nodes);
    let (child_paths, root_paths) = collect_relationships(&nodes);
    apply_relationships(&mut nodes, &records, &child_paths);
    let mut roots: Vec<TopologyNode> = root_paths
        .iter()
        .filter_map(|path| take_subtree(path, &mut nodes, &child_paths))
        .collect();
    sort_nodes(&mut roots);
    if !unplaced.is_empty() {
        unplaced.sort_by_key(|node| node.device_id);
        roots.push(unplaced_group(unplaced));
    }
    roots
}

fn base_node(record: &DeviceRecord, path: &str) -> TopologyNode {
    let metadata = record.metadata.as_ref();
    let interfaces = metadata
        .map(|value| value.interfaces.clone())
        .unwrap_or_default();
    let interface_count = if interfaces.is_empty() {
        count_interface_codes(&record.fingerprint.interfaces)
    } else {
        interfaces.len()
    };
    TopologyNode {
        path: path.to_owned(),
        port: port_label(path),
        kind: TopologyNodeKind::Device,
        origin: TopologyOrigin::UsbGuard,
        device_id: Some(record.id),
        label: record.display_name(),
        vid_pid: record.fingerprint.vid_pid.clone(),
        target: record.target,
        composite: interface_count > 1,
        interface_count,
        interfaces,
        metadata_available: metadata.is_some_and(DeviceMetadata::is_available),
        note: metadata.and_then(|value| value.note.clone()),
        children: Vec::new(),
    }
}

fn placeholder_node(path: &str) -> TopologyNode {
    let root = path.starts_with("usb");
    TopologyNode {
        path: path.to_owned(),
        port: port_label(path),
        kind: if root {
            TopologyNodeKind::RootHub
        } else {
            TopologyNodeKind::Hub
        },
        origin: TopologyOrigin::Placeholder,
        device_id: None,
        label: if root {
            "root hub (not listed by USBGuard)"
        } else {
            "hub (not listed by USBGuard)"
        }
        .to_owned(),
        vid_pid: None,
        target: None,
        composite: false,
        interface_count: 0,
        interfaces: Vec::new(),
        metadata_available: false,
        note: Some("parent path inferred from a child via-port; no USBGuard device".to_owned()),
        children: Vec::new(),
    }
}

fn unplaced_node(record: &DeviceRecord, reason: &str) -> TopologyNode {
    let mut node = base_node(record, &format!("~unplaced#{}", record.id.get()));
    node.kind = if node.composite {
        TopologyNodeKind::Composite
    } else {
        TopologyNodeKind::Device
    };
    if node.metadata_available && record.metadata.as_ref().is_some_and(metadata_is_hub) {
        node.kind = TopologyNodeKind::Hub;
        node.composite = false;
    }
    node.note = Some(match &node.note {
        Some(existing) => format!("{reason}; {existing}"),
        None => reason.to_owned(),
    });
    node
}

fn unplaced_group(mut nodes: Vec<TopologyNode>) -> TopologyNode {
    nodes.sort_by_key(|node| node.device_id);
    TopologyNode {
        path: UNPLACED_GROUP_PATH.to_owned(),
        port: None,
        kind: TopologyNodeKind::Unverified,
        origin: TopologyOrigin::Placeholder,
        device_id: None,
        label: "Unplaced USB devices (topology unavailable)".to_owned(),
        vid_pid: None,
        target: None,
        composite: false,
        interface_count: 0,
        interfaces: Vec::new(),
        metadata_available: false,
        note: Some(
            "USBGuard devices without a valid unique via-port; actions remain device-level"
                .to_owned(),
        ),
        children: nodes,
    }
}

fn insert_placeholder_ancestors(nodes: &mut BTreeMap<String, TopologyNode>) {
    let paths: Vec<String> = nodes.keys().cloned().collect();
    for path in paths {
        let mut current = path;
        while let Some(parent) = parent_port(&current) {
            if !nodes.contains_key(&parent) {
                nodes.insert(parent.clone(), placeholder_node(&parent));
            }
            current = parent;
        }
    }
}

fn collect_relationships(
    nodes: &BTreeMap<String, TopologyNode>,
) -> (BTreeMap<String, Vec<String>>, Vec<String>) {
    let mut children: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut roots = Vec::new();
    for path in nodes.keys() {
        match parent_port(path) {
            Some(parent) => children.entry(parent).or_default().push(path.clone()),
            None => roots.push(path.clone()),
        }
    }
    for paths in children.values_mut() {
        paths.sort_by(|left, right| path_cmp(left, right));
    }
    roots.sort_by(|left, right| path_cmp(left, right));
    (children, roots)
}

fn apply_relationships(
    nodes: &mut BTreeMap<String, TopologyNode>,
    records: &BTreeMap<String, &DeviceRecord>,
    child_paths: &BTreeMap<String, Vec<String>>,
) {
    let paths: Vec<String> = nodes.keys().cloned().collect();
    for path in paths {
        let has_children = child_paths.get(&path).is_some_and(|list| !list.is_empty());
        let Some(record) = records.get(&path).copied() else {
            continue;
        };
        let note = parent_hash_note(record, records);
        let Some(node) = nodes.get_mut(&path) else {
            continue;
        };
        let (kind, kind_note) = classify_node(record, node, &path, has_children);
        node.kind = kind;
        node.composite = kind == TopologyNodeKind::Composite;
        append_note(&mut node.note, kind_note);
        append_note(&mut node.note, note);
    }
}

fn classify_node(
    record: &DeviceRecord,
    node: &TopologyNode,
    path: &str,
    has_children: bool,
) -> (TopologyNodeKind, Option<String>) {
    if path.starts_with("usb") {
        return (TopologyNodeKind::RootHub, None);
    }
    let metadata_hub = record.metadata.as_ref().is_some_and(metadata_is_hub);
    let usbguard_hub = usbguard_has_hub_interface(record);
    if has_children || metadata_hub || usbguard_hub {
        let note = if !has_children || metadata_hub || usbguard_hub {
            None
        } else if node.metadata_available {
            Some("downstream devices share this path but metadata class is not hub".to_owned())
        } else {
            Some("hub inferred from downstream via-port paths; metadata unavailable".to_owned())
        };
        return (TopologyNodeKind::Hub, note);
    }
    if node.composite {
        (TopologyNodeKind::Composite, None)
    } else {
        (TopologyNodeKind::Device, None)
    }
}

fn append_note(target: &mut Option<String>, addition: Option<String>) {
    let Some(addition) = addition else {
        return;
    };
    match target {
        Some(existing) => {
            existing.push_str("; ");
            existing.push_str(&addition);
        }
        None => *target = Some(addition),
    }
}

fn parent_hash_note(
    record: &DeviceRecord,
    records: &BTreeMap<String, &DeviceRecord>,
) -> Option<String> {
    let path = record.fingerprint.via_port.as_deref()?;
    let parent = parent_port(path)?;
    let parent_record = records.get(&parent)?;
    let child_hash = record
        .fingerprint
        .parent_hash
        .as_deref()
        .filter(|value| !value.is_empty());
    let parent_hash = parent_record
        .fingerprint
        .hash
        .as_deref()
        .filter(|value| !value.is_empty());
    match (child_hash, parent_hash) {
        (Some(child), Some(parent)) if child != parent => {
            Some("parent-hash does not match the parent device at this path".to_owned())
        }
        _ => None,
    }
}

fn take_subtree(
    path: &str,
    nodes: &mut BTreeMap<String, TopologyNode>,
    children: &BTreeMap<String, Vec<String>>,
) -> Option<TopologyNode> {
    let mut node = nodes.remove(path)?;
    if let Some(child_paths) = children.get(path) {
        node.children = child_paths
            .iter()
            .filter_map(|child| take_subtree(child, nodes, children))
            .collect();
    }
    Some(node)
}

fn sort_nodes(nodes: &mut [TopologyNode]) {
    nodes.sort_by(|left, right| path_cmp(&left.path, &right.path));
}

fn metadata_is_hub(metadata: &DeviceMetadata) -> bool {
    metadata
        .device_class
        .as_ref()
        .is_some_and(|class| class.code == "09")
        || metadata
            .interfaces
            .iter()
            .any(|interface| interface.class_code == "09")
}

fn usbguard_has_hub_interface(record: &DeviceRecord) -> bool {
    record
        .fingerprint
        .interfaces
        .iter()
        .any(|value| interface_codes(value).contains(&0x09))
}

#[cfg(test)]
mod tests;
