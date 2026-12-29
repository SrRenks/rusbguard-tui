use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::domain::action_guard::{
    DeviceAction, MutationHold, MutationOutcome, OfferId, OfferKind, Persistence,
};
use crate::domain::backend::{RawDevice, RawRule};
use crate::domain::engine::{CandidateDevice, OfferSubject, OfferView, OperationReport};
use crate::domain::identity::{ConnectionGeneration, DeviceId, RuleId, SnapshotRevision};
use crate::domain::metadata::{
    DeviceMetadata, InterfaceMetadata, MetadataSource, RuntimePowerMetadata, class_descriptor,
};
use crate::domain::reject::{RejectAnalysis, RejectImpact};
use crate::domain::rule::{RulePersistence, RuleRecord};
use crate::domain::state::ReadOnlyState;

pub fn ready_state() -> ReadOnlyState {
    let mut state = ReadOnlyState::new(ConnectionGeneration::new(1));
    state.set_connected(ConnectionGeneration::new(1));
    state.replace_devices(vec![
        RawDevice {
            id: DeviceId::new(1),
            rule: "allow id 1d6b:0002 serial \"DEVICE-SERIAL-SECRET\" name \"Keyboard\" \
                   hash \"0123456789abcdef0123456789abcdef\" parent-hash \"PARENT-SECRET\" \
                   via-port \"usb1\""
                .to_owned(),
            metadata: None,
        },
        RawDevice {
            id: DeviceId::new(2),
            rule: "allow id 7777:8888 serial \"OTHER-SERIAL-SECRET\" name \"Storage\" \
                   hash \"11111111111111111111111111111111\""
                .to_owned(),
            metadata: None,
        },
    ]);
    state.replace_rules(vec![RawRule {
        id: RuleId::new(3),
        text: "reject name \"Keyboard\" serial \"RULE-SERIAL-SECRET\" hash \"RULE-HASH-SECRET\""
            .to_owned(),
    }]);
    state.set_implicit_policy_target("block");
    state.set_reject_analysis(clear_analysis());
    state
}

pub fn clear_analysis() -> RejectAnalysis {
    RejectAnalysis {
        impacts: BTreeMap::from([
            (
                DeviceId::new(1),
                RejectImpact::Clear {
                    checked_rule_ids: vec![RuleId::new(3)],
                },
            ),
            (
                DeviceId::new(2),
                RejectImpact::Clear {
                    checked_rule_ids: vec![RuleId::new(3)],
                },
            ),
        ]),
        candidates: BTreeMap::from([(RuleId::new(3), vec![])]),
        failed_rule_ids: vec![],
        unparseable_rule_ids: vec![],
    }
}

pub fn candidate_state() -> ReadOnlyState {
    let mut state = ready_state();
    state.set_reject_analysis(RejectAnalysis {
        impacts: BTreeMap::from([
            (
                DeviceId::new(1),
                RejectImpact::Candidate {
                    rule_ids: vec![RuleId::new(3)],
                },
            ),
            (
                DeviceId::new(2),
                RejectImpact::Candidate {
                    rule_ids: vec![RuleId::new(4)],
                },
            ),
        ]),
        candidates: BTreeMap::from([
            (RuleId::new(3), vec![DeviceId::new(1)]),
            (RuleId::new(4), vec![DeviceId::new(2)]),
        ]),
        failed_rule_ids: vec![],
        unparseable_rule_ids: vec![],
    });
    state
}

pub fn unknown_state() -> ReadOnlyState {
    let mut state = ready_state();
    state.set_reject_analysis(RejectAnalysis {
        impacts: BTreeMap::from([(
            DeviceId::new(1),
            RejectImpact::Unknown {
                rule_ids: vec![RuleId::new(3)],
                reason: "selector probe failed".to_owned(),
            },
        )]),
        candidates: BTreeMap::new(),
        failed_rule_ids: vec![RuleId::new(3)],
        unparseable_rule_ids: vec![],
    });
    state
}

pub fn session_rule_state() -> ReadOnlyState {
    let mut state = ready_state();
    state.replace_rules_for_test(vec![RuleRecord::session_added_for_test(
        RuleId::new(9),
        "allow name \"Keyboard\" serial \"SESSION-RULE-SECRET\"",
        RulePersistence::Temporary,
    )]);
    state.set_reject_analysis(clear_analysis());
    state
}

pub fn device_offer(state: &ReadOnlyState, action: DeviceAction) -> OfferView {
    device_offer_for(state, DeviceId::new(1), action)
}

pub fn device_offer_for(
    state: &ReadOnlyState,
    device_id: DeviceId,
    action: DeviceAction,
) -> OfferView {
    let device = state.device(device_id).expect("offer device");
    let analysis = state.reject_analysis().expect("reject analysis");
    OfferView {
        offer: test_offer(
            11,
            OfferKind::Device {
                action,
                persistence: Persistence::Temporary,
            },
            Duration::from_secs(60),
        ),
        subject: OfferSubject::Device {
            device_id,
            display_label: device.display_label(),
            action,
            persistence: Persistence::Temporary,
            current_target: device.target.expect("device target"),
            reject_impact: analysis.impact_for(device_id).expect("impact").clone(),
            reject_candidates: analysis.candidates.clone(),
        },
        connection_generation: state.generation(),
        snapshot_revision: state.snapshot_revision(),
    }
}

pub fn rule_offer(state: &ReadOnlyState) -> OfferView {
    let rule = state.rules().first().expect("session rule");
    OfferView {
        offer: test_offer(12, OfferKind::RuleRemoval, Duration::from_secs(60)),
        subject: OfferSubject::RuleRemoval {
            rule_id: rule.id,
            position: 0,
            candidate_devices: vec![CandidateDevice {
                device_id: DeviceId::new(2),
                current_target: Some(crate::domain::AuthorizationTarget::Allow),
            }],
        },
        connection_generation: state.generation(),
        snapshot_revision: state.snapshot_revision(),
    }
}

pub fn test_offer(
    id: u64,
    kind: OfferKind,
    ttl: Duration,
) -> crate::domain::action_guard::ActionOffer {
    crate::domain::action_guard::ActionOffer::for_test(id, kind, Instant::now() + ttl)
}

pub fn report(outcome: MutationOutcome, snapshot_revision: u64) -> OperationReport {
    OperationReport {
        operation_id: OfferId::new(11),
        outcome,
        failure: None,
        ambiguity: None,
        hold_active: outcome == MutationOutcome::OutcomeUnknown,
        hold_reconciled: outcome == MutationOutcome::OutcomeUnknown,
        snapshot_revision: SnapshotRevision::new(snapshot_revision),
    }
}

pub fn hold(reconciled: bool) -> MutationHold {
    MutationHold::for_test(OfferId::new(11), SnapshotRevision::new(10), reconciled)
}

fn sysfs_metadata(
    manufacturer: &str,
    product: &str,
    class_code: &str,
    interfaces: Vec<InterfaceMetadata>,
) -> DeviceMetadata {
    DeviceMetadata {
        source: MetadataSource::Sysfs,
        manufacturer: Some(manufacturer.to_owned()),
        product: Some(product.to_owned()),
        device_class: Some(class_descriptor(class_code.to_owned())),
        interfaces,
        runtime_power: Some(RuntimePowerMetadata {
            control: Some("auto".to_owned()),
            runtime_status: Some("suspended".to_owned()),
            autosuspend_delay_ms: Some("2000".to_owned()),
            wakeup: Some("enabled".to_owned()),
        }),
        kernel_authorized: Some(true),
        ..DeviceMetadata::default()
    }
}

fn iface(
    class: &str,
    subclass: &str,
    protocol: &str,
    number: &str,
    driver: &str,
) -> InterfaceMetadata {
    InterfaceMetadata {
        number: Some(number.to_owned()),
        class_code: class.to_owned(),
        subclass: subclass.to_owned(),
        protocol: protocol.to_owned(),
        driver: Some(driver.to_owned()),
    }
}

fn topology_raw(id: u32, rule: &str, metadata: Option<DeviceMetadata>) -> RawDevice {
    RawDevice {
        id: DeviceId::new(id),
        rule: rule.to_owned(),
        metadata,
    }
}

fn clear_for(ids: &[u32]) -> RejectAnalysis {
    RejectAnalysis {
        impacts: ids
            .iter()
            .map(|id| {
                (
                    DeviceId::new(*id),
                    RejectImpact::Clear {
                        checked_rule_ids: vec![],
                    },
                )
            })
            .collect(),
        candidates: BTreeMap::new(),
        failed_rule_ids: vec![],
        unparseable_rule_ids: vec![],
    }
}

fn ready_topology_state(devices: Vec<RawDevice>, ids: &[u32]) -> ReadOnlyState {
    let mut state = ReadOnlyState::new(ConnectionGeneration::new(1));
    state.set_connected(ConnectionGeneration::new(1));
    state.replace_devices(devices);
    state.replace_rules(Vec::new());
    state.set_implicit_policy_target("block");
    state.set_reject_analysis(clear_for(ids));
    state
}

pub fn topology_state() -> ReadOnlyState {
    let devices = vec![
        topology_raw(
            1,
            "allow id 1d6b:0002 name \"xHCI Host Controller\" hash \"0123456789abcdef0123456789abcdef\" via-port \"usb1\"",
            Some(sysfs_metadata(
                "Linux",
                "xHCI Host Controller",
                "09",
                vec![iface("09", "00", "00", "00", "hub")],
            )),
        ),
        topology_raw(
            2,
            "allow id 5555:6666 name \"Synthetic USB Hub\" hash \"11111111111111111111111111111111\" parent-hash \"0123456789abcdef0123456789abcdef\" via-port \"1-2\"",
            Some(sysfs_metadata(
                "Synthetic Hub Vendor",
                "Synthetic USB Hub",
                "09",
                vec![iface("09", "00", "02", "00", "hub")],
            )),
        ),
        topology_raw(
            3,
            "allow id 5555:6666 name \"Nested Hub\" hash \"22222222222222222222222222222222\" parent-hash \"11111111111111111111111111111111\" via-port \"1-2.1\"",
            Some(sysfs_metadata(
                "Synthetic Hub Vendor",
                "Nested Hub",
                "09",
                vec![iface("09", "00", "02", "00", "hub")],
            )),
        ),
        topology_raw(
            4,
            "allow id 1111:2222 name \"Synthetic USB Keyboard\" hash \"33333333333333333333333333333333\" parent-hash \"22222222222222222222222222222222\" via-port \"1-2.1.2\"",
            Some(sysfs_metadata(
                "Synthetic HID Vendor",
                "Synthetic USB Keyboard",
                "00",
                vec![iface("03", "01", "01", "00", "usbhid")],
            )),
        ),
        topology_raw(
            5,
            "allow id 3333:4444 name \"Synthetic USB Receiver\" serial \"SERIAL-SECRET\" hash \"44444444444444444444444444444444\" parent-hash \"11111111111111111111111111111111\" via-port \"1-2.4\"",
            Some(sysfs_metadata(
                "Synthetic Receiver Vendor",
                "Synthetic USB Receiver",
                "00",
                vec![
                    iface("03", "01", "02", "00", "usbhid"),
                    iface("03", "01", "01", "01", "usbhid"),
                ],
            )),
        ),
        topology_raw(
            6,
            "block id 7777:8888 name \"Unplaced Storage\"",
            Some(DeviceMetadata::unavailable("sysfs identity mismatch")),
        ),
    ];
    ready_topology_state(devices, &[1, 2, 3, 4, 5, 6])
}

pub fn placement_state() -> ReadOnlyState {
    let mut root = sysfs_metadata(
        "Linux",
        "Root Hub",
        "09",
        vec![iface("09", "00", "00", "00", "hub")],
    );
    root.removable = Some("unknown".to_owned());
    let mut camera = sysfs_metadata(
        "Synthetic Camera Vendor",
        "Integrated Camera",
        "0e",
        vec![iface("0e", "01", "00", "00", "uvcvideo")],
    );
    camera.removable = Some("fixed".to_owned());
    let mut stick = sysfs_metadata(
        "Synthetic Storage Vendor",
        "USB Stick",
        "00",
        vec![iface("08", "06", "50", "00", "usb-storage")],
    );
    stick.removable = Some("removable".to_owned());
    let mut dock = sysfs_metadata(
        "Synthetic Dock Vendor",
        "USB Dock",
        "09",
        vec![iface("09", "00", "02", "00", "hub")],
    );
    dock.removable = Some("fixed".to_owned());
    let mut child = sysfs_metadata(
        "Synthetic Child Vendor",
        "Dock Keyboard",
        "00",
        vec![iface("03", "01", "01", "00", "usbhid")],
    );
    child.removable = Some("fixed".to_owned());
    let devices = vec![
        topology_raw(
            1,
            "allow id 1d6b:0002 name \"Root Hub\" hash \"0123456789abcdef0123456789abcdef\" via-port \"usb1\"",
            Some(root),
        ),
        topology_raw(
            2,
            "allow id 04f2:b6d9 name \"Integrated Camera\" with-connect-type \"hardwired\" hash \"11111111111111111111111111111111\" parent-hash \"0123456789abcdef0123456789abcdef\" via-port \"1-2\"",
            Some(camera),
        ),
        topology_raw(
            3,
            "allow id 0781:5581 name \"USB Stick\" with-connect-type \"hotplug\" hash \"22222222222222222222222222222222\" parent-hash \"0123456789abcdef0123456789abcdef\" via-port \"1-3\"",
            Some(stick),
        ),
        topology_raw(
            4,
            "allow id 2109:2817 name \"USB Dock\" with-connect-type \"hotplug\" hash \"33333333333333333333333333333333\" parent-hash \"0123456789abcdef0123456789abcdef\" via-port \"1-4\"",
            Some(dock),
        ),
        topology_raw(
            5,
            "allow id 1234:5678 name \"Dock Keyboard\" hash \"44444444444444444444444444444444\" parent-hash \"33333333333333333333333333333333\" via-port \"1-4.2\"",
            Some(child),
        ),
    ];
    ready_topology_state(devices, &[1, 2, 3, 4, 5])
}

pub fn deep_topology_state() -> ReadOnlyState {
    let mut devices = vec![
        topology_raw(
            1,
            "allow id 1d6b:0002 name \"Root Hub\" hash \"0123456789abcdef0123456789abcdef\" via-port \"usb1\"",
            Some(sysfs_metadata(
                "Linux",
                "Root Hub",
                "09",
                vec![iface("09", "00", "01", "00", "hub")],
            )),
        ),
        topology_raw(
            2,
            "allow id 5555:6666 name \"Hub 1\" hash \"11111111111111111111111111111111\" parent-hash \"0123456789abcdef0123456789abcdef\" via-port \"1-2\"",
            Some(sysfs_metadata(
                "Synthetic Hub Vendor",
                "Hub 1",
                "09",
                vec![iface("09", "00", "02", "00", "hub")],
            )),
        ),
    ];
    for depth in 1..=5 {
        let id = 2 + depth;
        let port = format!("1-2{}", ".1".repeat(depth as usize));
        let hash = format!("{:032x}", id);
        let parent_hash = format!("{:032x}", id - 1);
        devices.push(topology_raw(
            id,
            &format!(
                "allow id 5555:6666 name \"Hub {id}\" hash \"{hash}\" parent-hash \"{parent_hash}\" via-port \"{port}\""
            ),
            Some(sysfs_metadata(
                "Synthetic Hub Vendor",
                &format!("Hub {id}"),
                "09",
                vec![iface("09", "00", "02", "00", "hub")],
            )),
        ));
    }
    let leaf_id = 9;
    let leaf_path = format!("1-2{}", ".1".repeat(6));
    devices.push(topology_raw(
        leaf_id,
        &format!(
            "allow id 1111:2222 name \"Deep Keyboard\" hash \"99999999999999999999999999999999\" parent-hash \"{:032x}\" via-port \"{leaf_path}\"",
            7
        ),
        Some(sysfs_metadata(
            "Test",
            "Deep Keyboard",
            "00",
            vec![iface("03", "01", "01", "00", "usbhid")],
        )),
    ));
    let ids: Vec<u32> = (1..=9).collect();
    ready_topology_state(devices, &ids)
}
