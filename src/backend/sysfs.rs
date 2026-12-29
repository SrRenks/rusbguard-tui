//! Read-only sysfs metadata lookup for display.
//!
//! The lookup is keyed by a strictly validated USBGuard `via-port` and only
//! attaches fields after the sysfs idVendor/idProduct match the USBGuard
//! device rule. It never decides authorization, identity or rule matching.

use std::fs;
use std::path::{Path, PathBuf};

use crate::domain::backend::RawDevice;
use crate::domain::device::DeviceRecord;
use crate::domain::metadata::{
    DeviceMetadata, InterfaceMetadata, MetadataSource, ParentMetadata, RuntimePowerMetadata,
    class_descriptor,
};
use crate::domain::topology::{parent_port, valid_port_path};

pub const SYSFS_USB_DEVICES: &str = "/sys/bus/usb/devices";
const MAX_INTERFACES: usize = 64;

#[derive(Debug, Clone)]
pub struct SysfsMetadataReader {
    root: PathBuf,
}

impl SysfsMetadataReader {
    pub fn system() -> Self {
        Self {
            root: PathBuf::from(SYSFS_USB_DEVICES),
        }
    }

    pub fn with_root(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn read(&self, raw: &RawDevice) -> DeviceMetadata {
        let record = DeviceRecord::parse(raw.id, &raw.rule);
        if record.parse_error.is_some() {
            return DeviceMetadata::unavailable(
                "USBGuard device rule could not be parsed; metadata unavailable",
            );
        }
        let Some(port) = record
            .fingerprint
            .via_port
            .as_deref()
            .filter(|value| valid_port_path(value))
        else {
            return DeviceMetadata::unavailable("via-port is missing or invalid");
        };
        let Some(vid_pid) = record.fingerprint.vid_pid.as_deref() else {
            return DeviceMetadata::unavailable("USBGuard VID:PID is missing");
        };
        let path = self.root.join(port);
        if !identity_matches(&path, vid_pid) {
            return DeviceMetadata::unavailable(
                "sysfs entry is missing or does not match the USBGuard via-port and VID:PID",
            );
        }
        let parent = parent_port(port).and_then(|parent| parent_metadata(&self.root, &parent));
        let device_class = read_optional(&path, "bDeviceClass").map(class_descriptor);
        DeviceMetadata {
            source: MetadataSource::Sysfs,
            manufacturer: read_optional(&path, "manufacturer"),
            product: read_optional(&path, "product"),
            device_class,
            speed: read_optional(&path, "speed"),
            parent,
            interfaces: read_interfaces(&path),
            runtime_power: read_runtime_power(&path),
            kernel_authorized: read_authorized(&path),
            removable: read_optional(&path, "removable"),
            note: None,
        }
    }
}

fn identity_matches(path: &Path, vid_pid: &str) -> bool {
    let Some((vendor, product)) = vid_pid.split_once(':') else {
        return false;
    };
    let Some(sys_vendor) = read_optional(path, "idVendor") else {
        return false;
    };
    let Some(sys_product) = read_optional(path, "idProduct") else {
        return false;
    };
    !sys_vendor.is_empty()
        && !sys_product.is_empty()
        && sys_vendor.eq_ignore_ascii_case(vendor.trim())
        && sys_product.eq_ignore_ascii_case(product.trim())
}

fn read_optional(path: &Path, name: &str) -> Option<String> {
    fs::read_to_string(path.join(name))
        .ok()
        .map(|value| value.trim().to_owned())
}

fn read_authorized(path: &Path) -> Option<bool> {
    match read_optional(path, "authorized")?.as_str() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

fn parent_metadata(root: &Path, parent: &str) -> Option<ParentMetadata> {
    let path = root.join(parent);
    if !path.is_dir() {
        return None;
    }
    let vendor = read_optional(&path, "idVendor");
    let product = read_optional(&path, "idProduct");
    let vid_pid = match (vendor, product) {
        (Some(vendor), Some(product)) if !vendor.is_empty() && !product.is_empty() => {
            Some(format!("{vendor}:{product}"))
        }
        _ => None,
    };
    Some(ParentMetadata {
        path: parent.to_owned(),
        manufacturer: read_optional(&path, "manufacturer"),
        product: read_optional(&path, "product"),
        vid_pid,
    })
}

fn read_interfaces(path: &Path) -> Vec<InterfaceMetadata> {
    let Ok(entries) = fs::read_dir(path) else {
        return Vec::new();
    };
    let mut interfaces: Vec<InterfaceMetadata> = entries
        .filter_map(Result::ok)
        .take(MAX_INTERFACES)
        .filter_map(|entry| {
            let interface_path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.contains(':') || !interface_path.join("bInterfaceClass").is_file() {
                return None;
            }
            let class_code = read_optional(&interface_path, "bInterfaceClass")?;
            let subclass = read_optional(&interface_path, "bInterfaceSubClass")?;
            let protocol = read_optional(&interface_path, "bInterfaceProtocol")?;
            let number = read_optional(&interface_path, "bInterfaceNumber")
                .filter(|value| !value.is_empty())
                .or_else(|| name.rsplit_once(':').map(|(_, suffix)| suffix.to_owned()));
            let driver = fs::read_link(interface_path.join("driver"))
                .ok()
                .and_then(|target| {
                    target
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                });
            Some(InterfaceMetadata {
                number,
                class_code: class_code.to_ascii_lowercase(),
                subclass: subclass.to_ascii_lowercase(),
                protocol: protocol.to_ascii_lowercase(),
                driver,
            })
        })
        .collect();
    interfaces.sort_by(|left, right| left.number.cmp(&right.number));
    interfaces
}

fn read_runtime_power(path: &Path) -> Option<RuntimePowerMetadata> {
    let power = path.join("power");
    let runtime = RuntimePowerMetadata {
        control: read_optional(&power, "control"),
        runtime_status: read_optional(&power, "runtime_status"),
        autosuspend_delay_ms: read_optional(&power, "autosuspend_delay_ms"),
        wakeup: read_optional(&power, "wakeup"),
    };
    if runtime.control.is_none()
        && runtime.runtime_status.is_none()
        && runtime.autosuspend_delay_ms.is_none()
        && runtime.wakeup.is_none()
    {
        return None;
    }
    Some(runtime)
}

#[cfg(test)]
mod tests;
