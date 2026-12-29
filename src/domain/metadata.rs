//! Optional read-only device metadata attached by the backend.
//!
//! USBGuard remains the authority for identity, matching and authorization.
//! These fields come from a read-only sysfs lookup keyed by the validated
//! `via-port` and are display-only; they never participate in guard decisions.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MetadataSource {
    #[default]
    Unavailable,
    Sysfs,
}

impl MetadataSource {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::Sysfs => "sysfs (read-only)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassDescriptor {
    pub code: String,
    pub name: Option<String>,
}

impl ClassDescriptor {
    pub fn label(&self) -> String {
        match &self.name {
            Some(name) => format!("{name} ({})", self.code),
            None => format!("class {}", self.code),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceMetadata {
    pub number: Option<String>,
    pub class_code: String,
    pub subclass: String,
    pub protocol: String,
    pub driver: Option<String>,
}

impl InterfaceMetadata {
    pub fn summary(&self) -> String {
        let class = match usb_class_name(&self.class_code) {
            Some(name) => format!(
                "{name} {}:{}:{}",
                self.class_code, self.subclass, self.protocol
            ),
            None => format!(
                "class {}:{}:{}",
                self.class_code, self.subclass, self.protocol
            ),
        };
        let role = interface_role(&self.class_code, &self.subclass, &self.protocol);
        let with_role = match role {
            Some(role) => format!("{class} ({role})"),
            None => class,
        };
        match &self.driver {
            Some(driver) if !driver.is_empty() => format!("{with_role}, driver {driver}"),
            _ => with_role,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentMetadata {
    pub path: String,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub vid_pid: Option<String>,
}

impl ParentMetadata {
    pub fn summary(&self) -> String {
        let identity = match (&self.manufacturer, &self.product, &self.vid_pid) {
            (Some(manufacturer), Some(product), Some(vid_pid)) => {
                format!("{manufacturer} {product} ({vid_pid})")
            }
            (None, Some(product), Some(vid_pid)) => format!("{product} ({vid_pid})"),
            (None, None, Some(vid_pid)) => vid_pid.clone(),
            (Some(manufacturer), Some(product), None) => format!("{manufacturer} {product}"),
            (Some(manufacturer), None, _) => manufacturer.clone(),
            (None, Some(product), None) => product.clone(),
            (None, None, None) => "identity not provided".to_owned(),
        };
        format!("{} — {identity}", self.path)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimePowerMetadata {
    pub control: Option<String>,
    pub runtime_status: Option<String>,
    pub autosuspend_delay_ms: Option<String>,
    pub wakeup: Option<String>,
}

impl RuntimePowerMetadata {
    pub fn summary(&self) -> String {
        format!(
            "control {} | status {} | delay {} | wakeup {}",
            self.control.as_deref().unwrap_or("unavailable"),
            self.runtime_status.as_deref().unwrap_or("unavailable"),
            self.autosuspend_delay_ms
                .as_deref()
                .map(|value| format!("{value} ms"))
                .unwrap_or_else(|| "unavailable".to_owned()),
            self.wakeup.as_deref().unwrap_or("unavailable"),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeviceMetadata {
    pub source: MetadataSource,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub device_class: Option<ClassDescriptor>,
    pub speed: Option<String>,
    pub parent: Option<ParentMetadata>,
    pub interfaces: Vec<InterfaceMetadata>,
    pub runtime_power: Option<RuntimePowerMetadata>,
    pub kernel_authorized: Option<bool>,
    pub removable: Option<String>,
    pub note: Option<String>,
}

impl DeviceMetadata {
    pub fn unavailable(note: impl Into<String>) -> Self {
        Self {
            source: MetadataSource::Unavailable,
            note: Some(note.into()),
            ..Self::default()
        }
    }

    pub fn is_available(&self) -> bool {
        self.source == MetadataSource::Sysfs
    }
}

pub fn usb_class_name(code: &str) -> Option<&'static str> {
    match code.to_ascii_lowercase().as_str() {
        "00" => Some("defined at interface"),
        "01" => Some("audio"),
        "02" => Some("communications"),
        "03" => Some("HID"),
        "05" => Some("physical"),
        "06" => Some("imaging"),
        "07" => Some("printer"),
        "08" => Some("mass storage"),
        "09" => Some("hub"),
        "0a" => Some("CDC data"),
        "0b" => Some("smart card"),
        "0d" => Some("content security"),
        "0e" => Some("video"),
        "0f" => Some("personal healthcare"),
        "dc" => Some("diagnostic"),
        "e0" => Some("wireless"),
        "ef" => Some("miscellaneous"),
        "fe" => Some("application-specific"),
        "ff" => Some("vendor-specific"),
        _ => None,
    }
}

pub fn interface_role(class_code: &str, subclass: &str, protocol: &str) -> Option<&'static str> {
    match (
        class_code.to_ascii_lowercase().as_str(),
        subclass.to_ascii_lowercase().as_str(),
        protocol.to_ascii_lowercase().as_str(),
    ) {
        ("03", "01", "01") => Some("keyboard"),
        ("03", "01", "02") => Some("mouse"),
        ("03", "01", "00") => Some("boot interface"),
        ("03", "00", "00") => Some("HID"),
        ("09", _, _) => Some("hub"),
        ("08", _, _) => Some("mass storage"),
        ("0e", _, _) => Some("video"),
        ("e0", _, _) => Some("wireless"),
        ("ff", _, _) => Some("vendor-specific"),
        _ => None,
    }
}

pub fn class_descriptor(code: String) -> ClassDescriptor {
    let lower = code.to_ascii_lowercase();
    let name = usb_class_name(&lower).map(str::to_owned);
    ClassDescriptor { code: lower, name }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_and_unknown_class_names_are_not_invented() {
        assert_eq!(usb_class_name("03"), Some("HID"));
        assert_eq!(interface_role("03", "01", "02"), Some("mouse"));
        assert_eq!(interface_role("03", "09", "09"), None);
        assert_eq!(usb_class_name("aa"), None);
        assert_eq!(class_descriptor("AA".to_owned()).label(), "class aa");
    }

    #[test]
    fn interface_summary_includes_role_and_driver() {
        let interface = InterfaceMetadata {
            number: Some("1.1".to_owned()),
            class_code: "03".to_owned(),
            subclass: "01".to_owned(),
            protocol: "01".to_owned(),
            driver: Some("usbhid".to_owned()),
        };
        let summary = interface.summary();
        assert!(summary.contains("HID 03:01:01 (keyboard)"));
        assert!(summary.contains("driver usbhid"));
    }

    #[test]
    fn parent_summary_marks_missing_identity() {
        let parent = ParentMetadata {
            path: "1-2".to_owned(),
            manufacturer: Some("Synthetic Hub Vendor".to_owned()),
            product: Some("Synthetic USB Hub".to_owned()),
            vid_pid: Some("5555:6666".to_owned()),
        };
        assert_eq!(
            parent.summary(),
            "1-2 — Synthetic Hub Vendor Synthetic USB Hub (5555:6666)"
        );
    }
}
