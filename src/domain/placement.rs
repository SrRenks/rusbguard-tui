//! Evidence-based physical placement classification for display only.
//!
//! USBGuard remains the authority for authorization. This classification uses
//! USBGuard's `with-connect-type`, the read-only sysfs `removable` attribute and
//! the USB port path. When evidence is missing or contradictory in an
//! unprovable way, the result stays Unknown instead of guessing.

use crate::domain::device::DeviceRecord;
use crate::domain::topology::{parent_port, valid_port_path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacementExposure {
    RootHub,
    Internal,
    External,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevicePlacement {
    pub exposure: PlacementExposure,
    pub path_known: bool,
    pub via_hub_or_dock: bool,
    pub connect_type: Option<String>,
    pub removable: Option<String>,
    pub inherited_external: bool,
}

impl DevicePlacement {
    pub const fn column_symbol(&self) -> &'static str {
        match self.exposure {
            PlacementExposure::External => "E",
            PlacementExposure::Internal => "I",
            PlacementExposure::RootHub => "R",
            PlacementExposure::Unknown => "?",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match (self.exposure, self.via_hub_or_dock) {
            (PlacementExposure::RootHub, _) => "root hub",
            (PlacementExposure::Internal, false) => "internal",
            (PlacementExposure::External, false) => "external",
            (PlacementExposure::Internal, true) => "int hub",
            (PlacementExposure::External, true) => "ext hub",
            (PlacementExposure::Unknown, false) => "unknown",
            (PlacementExposure::Unknown, true) => "? hub",
        }
    }

    pub fn summary(&self) -> String {
        match (self.exposure, self.via_hub_or_dock) {
            (PlacementExposure::RootHub, _) => "root hub/controller".to_owned(),
            (PlacementExposure::Internal, false) => "internal device on a direct port".to_owned(),
            (PlacementExposure::External, false) => "external device on a direct port".to_owned(),
            (PlacementExposure::Internal, true) => {
                "internal device through a hub or dock".to_owned()
            }
            (PlacementExposure::External, true) => {
                "external device through a hub or dock".to_owned()
            }
            (PlacementExposure::Unknown, false) => {
                "placement unknown; no reliable port evidence".to_owned()
            }
            (PlacementExposure::Unknown, true) => {
                "placement unknown; through a hub or dock".to_owned()
            }
        }
    }

    pub fn evidence(&self) -> String {
        if self.exposure == PlacementExposure::RootHub {
            return "controller root hub".to_owned();
        }
        let mut parts = vec![
            format!(
                "USBGuard connect type {}",
                self.connect_type.as_deref().unwrap_or("not provided")
            ),
            format!(
                "sysfs removable {}",
                self.removable.as_deref().unwrap_or("unavailable")
            ),
            if !self.path_known {
                "port path unavailable".to_owned()
            } else if self.via_hub_or_dock {
                "through hub or dock".to_owned()
            } else {
                "direct root-hub port".to_owned()
            },
        ];
        if self.inherited_external {
            parts.push("external parent hub/dock".to_owned());
        }
        parts.join("; ")
    }

    pub fn sort_rank(&self) -> u8 {
        match (self.exposure, self.via_hub_or_dock) {
            (PlacementExposure::External, false) => 0,
            (PlacementExposure::External, true) => 1,
            (PlacementExposure::Unknown, false) => 2,
            (PlacementExposure::Unknown, true) => 3,
            (PlacementExposure::Internal, true) => 4,
            (PlacementExposure::Internal, false) => 5,
            (PlacementExposure::RootHub, _) => 6,
        }
    }
}

pub fn classify_device(device: &DeviceRecord, devices: &[&DeviceRecord]) -> DevicePlacement {
    let connect_type = normalize(device.fingerprint.connect_type.as_deref());
    let removable = normalize(
        device
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.removable.as_deref()),
    );
    let Some(path) = device
        .fingerprint
        .via_port
        .as_deref()
        .filter(|path| valid_port_path(path))
    else {
        return DevicePlacement {
            exposure: PlacementExposure::Unknown,
            path_known: false,
            via_hub_or_dock: false,
            connect_type,
            removable,
            inherited_external: false,
        };
    };
    if path.starts_with("usb") {
        return DevicePlacement {
            exposure: PlacementExposure::RootHub,
            path_known: true,
            via_hub_or_dock: false,
            connect_type,
            removable,
            inherited_external: false,
        };
    }
    let via_hub_or_dock = path
        .split_once('-')
        .is_some_and(|(_, ports)| ports.contains('.'));
    let inherited_external = ancestors(device, devices)
        .into_iter()
        .any(is_external_ancestor);
    let exposure = exposure_from(
        connect_type.as_deref(),
        removable.as_deref(),
        inherited_external,
    );
    DevicePlacement {
        exposure,
        path_known: true,
        via_hub_or_dock,
        connect_type,
        removable,
        inherited_external,
    }
}

fn exposure_from(
    connect_type: Option<&str>,
    removable: Option<&str>,
    inherited_external: bool,
) -> PlacementExposure {
    if inherited_external {
        return PlacementExposure::External;
    }
    let connect_exposure = match connect_type {
        Some("hotplug") => Some(PlacementExposure::External),
        Some("hardwired" | "not used") => Some(PlacementExposure::Internal),
        _ => None,
    };
    let removable_exposure = match removable {
        Some("removable") => Some(PlacementExposure::External),
        Some("fixed") => Some(PlacementExposure::Internal),
        _ => None,
    };
    match (connect_exposure, removable_exposure) {
        (Some(connect), Some(removable)) if connect != removable => PlacementExposure::Unknown,
        (Some(exposure), _) | (None, Some(exposure)) => exposure,
        (None, None) => PlacementExposure::Unknown,
    }
}

fn ancestors<'a>(device: &DeviceRecord, devices: &'a [&'a DeviceRecord]) -> Vec<&'a DeviceRecord> {
    let mut result = Vec::new();
    let mut current = device.fingerprint.via_port.clone();
    while let Some(parent) = current.as_deref().and_then(parent_port) {
        if let Some(record) = devices
            .iter()
            .find(|candidate| candidate.fingerprint.via_port.as_deref() == Some(parent.as_str()))
        {
            result.push(*record);
        }
        current = Some(parent);
    }
    result
}

fn is_external_ancestor(device: &DeviceRecord) -> bool {
    normalize(device.fingerprint.connect_type.as_deref()).as_deref() == Some("hotplug")
        || normalize(
            device
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.removable.as_deref()),
        )
        .as_deref()
            == Some("removable")
}

fn normalize(value: Option<&str>) -> Option<String> {
    let value = value?.trim().to_ascii_lowercase();
    (!value.is_empty()).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::device::DeviceRecord;
    use crate::domain::identity::DeviceId;
    use crate::domain::metadata::{DeviceMetadata, MetadataSource};

    fn device(id: u32, rule: &str, removable: Option<&str>) -> DeviceRecord {
        let mut record = DeviceRecord::parse(DeviceId::new(id), rule);
        record.metadata = Some(DeviceMetadata {
            source: MetadataSource::Sysfs,
            removable: removable.map(str::to_owned),
            ..DeviceMetadata::default()
        });
        record
    }

    fn classify(device: &DeviceRecord, all: &[DeviceRecord]) -> DevicePlacement {
        let refs: Vec<&DeviceRecord> = all.iter().collect();
        classify_device(device, &refs)
    }

    #[test]
    fn hardwired_camera_is_internal_and_direct() {
        let camera = device(
            1,
            "allow id 04f2:b6d9 with-connect-type \"hardwired\" via-port \"3-1\"",
            Some("fixed"),
        );
        let placement = classify(&camera, std::slice::from_ref(&camera));
        assert_eq!(placement.exposure, PlacementExposure::Internal);
        assert!(!placement.via_hub_or_dock);
        assert_eq!(placement.short_label(), "internal");
    }

    #[test]
    fn hotplug_stick_is_external_and_direct() {
        let stick = device(
            1,
            "allow id 0781:5581 with-connect-type \"hotplug\" via-port \"1-2\"",
            Some("removable"),
        );
        let placement = classify(&stick, std::slice::from_ref(&stick));
        assert_eq!(placement.exposure, PlacementExposure::External);
        assert!(!placement.via_hub_or_dock);
        assert_eq!(placement.short_label(), "external");
    }

    #[test]
    fn dock_child_inherits_external_exposure_and_hub_path() {
        let dock = device(
            1,
            "allow id 2109:2817 with-connect-type \"hotplug\" via-port \"1-2\"",
            Some("fixed"),
        );
        let child = device(2, "allow id 0781:5581 via-port \"1-2.3\"", Some("fixed"));
        let placement = classify(&child, &[dock, child.clone()]);
        assert_eq!(placement.exposure, PlacementExposure::External);
        assert!(placement.via_hub_or_dock);
        assert!(placement.inherited_external);
        assert_eq!(placement.short_label(), "ext hub");
    }

    #[test]
    fn missing_evidence_stays_unknown_and_not_used_is_internal() {
        let unknown = device(1, "allow id 1234:5678 via-port \"2-1\"", None);
        assert_eq!(
            classify(&unknown, std::slice::from_ref(&unknown)).exposure,
            PlacementExposure::Unknown
        );
        let bluetooth = device(
            1,
            "allow id 8087:0029 with-connect-type \"not used\" via-port \"1-5\"",
            Some("fixed"),
        );
        assert_eq!(
            classify(&bluetooth, std::slice::from_ref(&bluetooth)).exposure,
            PlacementExposure::Internal
        );
    }

    #[test]
    fn root_hub_is_not_labeled_internal_or_external() {
        let root = device(1, "allow id 1d6b:0002 via-port \"usb1\"", Some("unknown"));
        let placement = classify(&root, std::slice::from_ref(&root));
        assert_eq!(placement.exposure, PlacementExposure::RootHub);
        assert_eq!(placement.short_label(), "root hub");
    }

    #[test]
    fn missing_path_and_conflicting_evidence_stay_unknown() {
        let no_path = device(1, "allow id 1234:5678", Some("fixed"));
        let placement = classify(&no_path, std::slice::from_ref(&no_path));
        assert_eq!(placement.exposure, PlacementExposure::Unknown);
        assert!(!placement.path_known);
        assert!(placement.evidence().contains("port path unavailable"));

        let conflict = device(
            1,
            "allow id 0781:5581 with-connect-type \"hardwired\" via-port \"1-2\"",
            Some("removable"),
        );
        let placement = classify(&conflict, std::slice::from_ref(&conflict));
        assert_eq!(placement.exposure, PlacementExposure::Unknown);
        assert!(
            placement
                .evidence()
                .contains("USBGuard connect type hardwired")
        );
        assert!(placement.evidence().contains("sysfs removable removable"));
    }
}
