use std::collections::BTreeSet;

use super::*;
use crate::domain::device::{AuthorizationTarget, DeviceRecord};
use crate::domain::identity::DeviceId;
use crate::domain::metadata::{DeviceMetadata, InterfaceMetadata, MetadataSource};
use crate::domain::topology::{parent_port, port_label, valid_port_path};

fn metadata(hub: bool, interfaces: Vec<InterfaceMetadata>) -> DeviceMetadata {
    DeviceMetadata {
        source: MetadataSource::Sysfs,
        manufacturer: Some("Vendor".to_owned()),
        product: Some("Product".to_owned()),
        device_class: Some(crate::domain::metadata::class_descriptor(
            if hub { "09" } else { "00" }.to_owned(),
        )),
        interfaces,
        ..DeviceMetadata::default()
    }
}

fn interface(class: &str, subclass: &str, protocol: &str) -> InterfaceMetadata {
    InterfaceMetadata {
        number: None,
        class_code: class.to_owned(),
        subclass: subclass.to_owned(),
        protocol: protocol.to_owned(),
        driver: None,
    }
}

fn device(id: u32, port: &str, options: DeviceOptions) -> DeviceRecord {
    let mut rule = format!("allow id 1:2 name \"Device {id}\"");
    if !port.is_empty() {
        rule.push_str(&format!(" via-port \"{port}\""));
    }
    if let Some(hash) = options.hash {
        rule.push_str(&format!(" hash \"{hash}\""));
    }
    if let Some(parent_hash) = options.parent_hash {
        rule.push_str(&format!(" parent-hash \"{parent_hash}\""));
    }
    let mut record = DeviceRecord::parse(DeviceId::new(id), &rule);
    record.metadata = options.metadata;
    record
}

#[derive(Default)]
struct DeviceOptions {
    metadata: Option<DeviceMetadata>,
    hash: Option<&'static str>,
    parent_hash: Option<&'static str>,
}

fn plain(id: u32, port: &str) -> DeviceRecord {
    device(id, port, DeviceOptions::default())
}

fn hub(id: u32, port: &str) -> DeviceRecord {
    device(
        id,
        port,
        DeviceOptions {
            metadata: Some(metadata(true, vec![interface("09", "00", "02")])),
            ..DeviceOptions::default()
        },
    )
}

#[test]
fn nested_hubs_ports_and_composite_devices_keep_actual_relations() {
    let devices = vec![
        hub(1, "usb1"),
        hub(2, "1-2"),
        hub(3, "1-2.1"),
        device(
            4,
            "1-2.1.2",
            DeviceOptions {
                metadata: Some(metadata(false, vec![interface("03", "01", "01")])),
                ..DeviceOptions::default()
            },
        ),
        device(
            5,
            "1-2.4",
            DeviceOptions {
                metadata: Some(metadata(
                    false,
                    vec![interface("03", "01", "02"), interface("03", "01", "01")],
                )),
                ..DeviceOptions::default()
            },
        ),
        hub(6, "usb2"),
    ];
    let topology = Topology::build(&devices);
    assert_eq!(topology.roots.len(), 2);
    let root = topology.find_node("usb1").expect("root hub");
    assert_eq!(root.kind, TopologyNodeKind::RootHub);
    assert_eq!(root.children[0].path, "1-2");
    let hub_node = topology.find_node("1-2").expect("external hub");
    assert_eq!(hub_node.kind, TopologyNodeKind::Hub);
    assert_eq!(hub_node.port.as_deref(), Some("2"));
    assert_eq!(hub_node.children[0].path, "1-2.1");
    assert_eq!(hub_node.children[1].path, "1-2.4");
    let composite = topology.find_node("1-2.4").expect("composite");
    assert_eq!(composite.kind, TopologyNodeKind::Composite);
    assert_eq!(composite.interface_count, 2);
    assert!(
        composite
            .interfaces
            .iter()
            .all(|iface| iface.class_code == "03")
    );
    assert!(!composite.has_children());
    let leaf = topology.find_node("1-2.1.2").expect("leaf");
    assert_eq!(leaf.kind, TopologyNodeKind::Device);
    assert_eq!(leaf.port.as_deref(), Some("2"));
    assert_eq!(leaf.descendant_device_count(), 0);
    assert_eq!(hub_node.descendant_device_count(), 3);
    assert_eq!(topology.max_depth(), 4);
    let breadcrumb = topology.breadcrumb("1-2.1.2");
    assert_eq!(
        breadcrumb
            .iter()
            .map(|node| node.path.as_str())
            .collect::<Vec<_>>(),
        vec!["usb1", "1-2", "1-2.1", "1-2.1.2"]
    );
    assert_eq!(topology.breadcrumb("1-2.1.2")[1].port.as_deref(), Some("2"));
}

#[test]
fn deep_and_wide_topologies_are_not_depth_limited() {
    let mut devices = vec![hub(1, "usb1"), hub(2, "1-2")];
    let mut path = "1-2".to_owned();
    for index in 0..24 {
        path.push_str(".1");
        devices.push(hub(10 + index, &path));
    }
    let deep_path = format!("{path}.7");
    devices.push(plain(100, &deep_path));
    let mut wide = vec![hub(1, "usb1"), hub(2, "1-2")];
    for port in 1..=48 {
        wide.push(plain(100 + port, &format!("1-2.{port}")));
    }
    let deep = Topology::build(&devices);
    assert!(deep.max_depth() >= 26);
    assert!(deep.find_node(&deep_path).is_some());
    assert_eq!(deep.all_nodes().len(), devices.len());
    let wide_topology = Topology::build(&wide);
    assert_eq!(
        wide_topology.find_node("1-2").expect("hub").children.len(),
        48
    );
    assert_eq!(
        wide_topology
            .find_node("1-2")
            .expect("hub")
            .descendant_device_count(),
        48
    );
}

#[test]
fn missing_metadata_and_parent_hash_mismatch_keep_devices_visible() {
    let mut child = plain(2, "1-2.4");
    child.fingerprint.parent_hash = Some("WRONG".to_owned());
    let devices = vec![
        device(
            1,
            "1-2",
            DeviceOptions {
                metadata: None,
                hash: Some("PARENT-HASH"),
                ..DeviceOptions::default()
            },
        ),
        child,
        device(
            3,
            "1-2.5",
            DeviceOptions {
                metadata: Some(DeviceMetadata::unavailable("sysfs mismatch")),
                ..DeviceOptions::default()
            },
        ),
    ];
    let topology = Topology::build(&devices);
    let hub_node = topology
        .find_node("1-2")
        .expect("hub inferred from children");
    assert_eq!(hub_node.kind, TopologyNodeKind::Hub);
    assert!(!hub_node.metadata_available);
    assert!(hub_node.note.is_some());
    let child = topology.find_node("1-2.4").expect("child kept");
    assert!(!child.metadata_available);
    assert!(
        child
            .note
            .as_deref()
            .is_some_and(|note| note.contains("parent-hash"))
    );
    let mismatch = topology.find_node("1-2.5").expect("mismatch device kept");
    assert_eq!(mismatch.kind, TopologyNodeKind::Device);
    assert!(
        mismatch
            .note
            .as_deref()
            .is_some_and(|note| note.contains("sysfs mismatch"))
    );
    assert_eq!(
        topology
            .all_nodes()
            .iter()
            .filter(|node| node.device_id.is_some())
            .count(),
        devices.len()
    );
    assert_eq!(
        topology.find_node("usb1").expect("placeholder root").origin,
        TopologyOrigin::Placeholder
    );
}

#[test]
fn unlisted_parents_are_placeholders_and_unplaced_devices_remain_visible() {
    let devices = vec![
        plain(1, "1-2.4.5"),
        plain(2, ""),
        plain(3, "../outside"),
        plain(4, "1-2.9"),
        plain(5, "1-2.9"),
    ];
    let topology = Topology::build(&devices);
    for path in ["usb1", "1-2", "1-2.4"] {
        let node = topology.find_node(path).expect("placeholder ancestor");
        assert_eq!(node.origin, TopologyOrigin::Placeholder);
        assert!(node.device_id.is_none());
        assert!(!node.is_actionable());
    }
    assert_eq!(
        topology.find_node("usb1").expect("root").kind,
        TopologyNodeKind::RootHub
    );
    assert_eq!(
        topology.find_node("1-2").expect("hub").kind,
        TopologyNodeKind::Hub
    );
    let group = topology
        .find_node(UNPLACED_GROUP_PATH)
        .expect("unplaced group");
    assert_eq!(group.kind, TopologyNodeKind::Unverified);
    assert!(!group.is_actionable());
    assert_eq!(group.children.len(), 3);
    assert!(group.children.iter().all(|node| node.device_id.is_some()));
    let mut ids: Vec<u32> = topology
        .all_nodes()
        .iter()
        .filter_map(|node| node.device_id.map(|id| id.get()))
        .collect();
    ids.sort_unstable();
    assert_eq!(ids, vec![1, 2, 3, 4, 5]);
}

#[test]
fn collapsed_visibility_keeps_children_out_of_view() {
    let devices = vec![hub(1, "usb1"), hub(2, "1-2"), plain(3, "1-2.1")];
    let topology = Topology::build(&devices);
    let mut collapsed = BTreeSet::new();
    collapsed.insert("usb1".to_owned());
    let visible = topology.visible_nodes(&collapsed);
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].node.path, "usb1");
    collapsed.clear();
    let visible = topology.visible_nodes(&collapsed);
    assert_eq!(
        visible
            .iter()
            .map(|entry| entry.node.path.as_str())
            .collect::<Vec<_>>(),
        vec!["usb1", "1-2", "1-2.1"]
    );
    assert_eq!(visible[2].depth, 2);
}

#[test]
fn port_paths_are_strictly_validated() {
    for valid in ["usb1", "usb12", "1-2", "1-2.4", "10-1.2.3.4"] {
        assert!(valid_port_path(valid), "{valid}");
    }
    for invalid in [
        "", "usb", "usb-1", "1", "1-", "-2", "1-2.", "1-2..3", "../x", "1-2/x",
    ] {
        assert!(!valid_port_path(invalid), "{invalid}");
    }
    assert_eq!(parent_port("1-2.4").as_deref(), Some("1-2"));
    assert_eq!(parent_port("1-2").as_deref(), Some("usb1"));
    assert_eq!(parent_port("usb1"), None);
    assert_eq!(port_label("1-2.4").as_deref(), Some("4"));
    assert_eq!(port_label("usb1"), None);
}

#[test]
fn usbguard_interface_set_fallback_marks_composite_when_metadata_is_missing() {
    let record = DeviceRecord::parse(
        DeviceId::new(8),
        "allow id 3333:4444 name \"Receiver\" via-port \"1-2.4\" with-interface { 03:01:02 03:01:01 }",
    );
    let topology = Topology::build(&[record]);
    let node = topology.find_node("1-2.4").expect("device");
    assert_eq!(node.kind, TopologyNodeKind::Composite);
    assert_eq!(node.interface_count, 2);
    assert_eq!(node.target, Some(AuthorizationTarget::Allow));
    assert!(!node.metadata_available);
}
