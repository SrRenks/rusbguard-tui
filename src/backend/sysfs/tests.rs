use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::backend::sysfs::SysfsMetadataReader;
use crate::domain::backend::RawDevice;
use crate::domain::identity::DeviceId;
use crate::domain::metadata::MetadataSource;

static NEXT_TREE: AtomicU64 = AtomicU64::new(0);

struct TempTree {
    root: PathBuf,
}

impl TempTree {
    fn new() -> Self {
        let id = NEXT_TREE.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("rusbguard-sysfs-test-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create fixture root");
        Self { root }
    }

    fn write(&self, relative: &str, value: &str) {
        let path = self.root.join(relative);
        fs::create_dir_all(path.parent().expect("parent")).expect("create dir");
        fs::write(path, value).expect("write fixture file");
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn raw(rule: &str) -> RawDevice {
    RawDevice {
        id: DeviceId::new(7),
        rule: rule.to_owned(),
        metadata: None,
    }
}

fn write_receiver(tree: &TempTree) {
    for (file, value) in [
        ("idVendor", "3333"),
        ("idProduct", "4444"),
        ("manufacturer", "Synthetic Receiver Vendor"),
        ("product", "Synthetic USB Receiver"),
        ("bDeviceClass", "00"),
        ("speed", "12"),
        ("authorized", "1"),
        ("removable", "removable"),
    ] {
        tree.write(&format!("1-2.4/{file}"), value);
    }
    for (file, value) in [
        ("control", "auto"),
        ("runtime_status", "suspended"),
        ("autosuspend_delay_ms", "2000"),
        ("wakeup", "enabled"),
    ] {
        tree.write(&format!("1-2.4/power/{file}"), value);
    }
    for (file, value) in [
        ("bInterfaceClass", "03"),
        ("bInterfaceSubClass", "01"),
        ("bInterfaceProtocol", "02"),
        ("bInterfaceNumber", "00"),
    ] {
        tree.write(&format!("1-2.4/1-2.4:1.0/{file}"), value);
    }
    for (file, value) in [
        ("bInterfaceClass", "03"),
        ("bInterfaceSubClass", "01"),
        ("bInterfaceProtocol", "01"),
        ("bInterfaceNumber", "01"),
    ] {
        tree.write(&format!("1-2.4/1-2.4:1.1/{file}"), value);
    }
    for (file, value) in [
        ("idVendor", "5555"),
        ("idProduct", "6666"),
        ("manufacturer", "Synthetic Hub Vendor"),
        ("product", "Synthetic USB Hub"),
    ] {
        tree.write(&format!("1-2/{file}"), value);
    }
}

#[cfg(unix)]
fn write_driver_link(tree: &TempTree) {
    std::os::unix::fs::symlink("usbhid", tree.root.join("1-2.4/1-2.4:1.0/driver"))
        .expect("driver link");
}

#[test]
fn reads_only_verified_sysfs_metadata() {
    let tree = TempTree::new();
    write_receiver(&tree);
    #[cfg(unix)]
    write_driver_link(&tree);
    let reader = SysfsMetadataReader::with_root(tree.root.clone());
    let metadata = reader.read(&raw(
        "allow id 3333:4444 name \"Synthetic USB Receiver\" via-port \"1-2.4\"",
    ));
    assert_eq!(metadata.source, MetadataSource::Sysfs);
    assert_eq!(
        metadata.manufacturer.as_deref(),
        Some("Synthetic Receiver Vendor")
    );
    assert_eq!(metadata.product.as_deref(), Some("Synthetic USB Receiver"));
    assert_eq!(metadata.speed.as_deref(), Some("12"));
    assert_eq!(metadata.kernel_authorized, Some(true));
    assert_eq!(metadata.removable.as_deref(), Some("removable"));
    assert_eq!(metadata.interfaces.len(), 2);
    assert_eq!(metadata.interfaces[0].class_code, "03");
    #[cfg(unix)]
    assert_eq!(metadata.interfaces[0].driver.as_deref(), Some("usbhid"));
    let parent = metadata.parent.expect("parent metadata");
    assert_eq!(parent.path, "1-2");
    assert_eq!(parent.vid_pid.as_deref(), Some("5555:6666"));
    let runtime = metadata.runtime_power.expect("runtime power");
    assert_eq!(runtime.control.as_deref(), Some("auto"));
    assert_eq!(runtime.runtime_status.as_deref(), Some("suspended"));
    assert_eq!(runtime.autosuspend_delay_ms.as_deref(), Some("2000"));
}

#[test]
fn missing_and_empty_fields_remain_distinct() {
    let tree = TempTree::new();
    write_receiver(&tree);
    fs::write(tree.root.join("1-2.4/manufacturer"), "").expect("empty manufacturer");
    let metadata = SysfsMetadataReader::with_root(tree.root.clone())
        .read(&raw("allow id 3333:4444 via-port \"1-2.4\""));
    assert_eq!(metadata.manufacturer.as_deref(), Some(""));
    fs::remove_file(tree.root.join("1-2.4/product")).expect("remove product");
    let metadata = SysfsMetadataReader::with_root(tree.root.clone())
        .read(&raw("allow id 3333:4444 via-port \"1-2.4\""));
    assert_eq!(metadata.product, None);
}

#[test]
fn identity_mismatch_returns_unavailable_without_leaking_metadata() {
    let tree = TempTree::new();
    write_receiver(&tree);
    fs::write(tree.root.join("1-2.4/idProduct"), "9999").expect("mismatched product");
    let metadata = SysfsMetadataReader::with_root(tree.root.clone()).read(&raw(
        "allow id 3333:4444 name \"Receiver\" via-port \"1-2.4\"",
    ));
    assert_eq!(metadata.source, MetadataSource::Unavailable);
    assert!(metadata.manufacturer.is_none());
    assert!(
        metadata
            .note
            .as_deref()
            .is_some_and(|note| note.contains("does not match"))
    );
}

#[test]
fn invalid_or_missing_via_port_is_rejected_before_filesystem_access() {
    let tree = TempTree::new();
    fs::create_dir_all(tree.root.join("outside")).expect("outside dir");
    fs::write(tree.root.join("outside/idVendor"), "260d").expect("outside vendor");
    fs::write(tree.root.join("outside/idProduct"), "1074").expect("outside product");
    let reader = SysfsMetadataReader::with_root(tree.root.clone());
    for port in ["../outside", "1-2.4/../outside", "usb", "1-2.", "1--2"] {
        let metadata = reader.read(&raw(&format!("allow id 3333:4444 via-port \"{port}\"")));
        assert_eq!(metadata.source, MetadataSource::Unavailable);
        assert!(metadata.manufacturer.is_none());
    }
    let missing = reader.read(&raw("allow id 3333:4444 via-port \"1-9.9\""));
    assert_eq!(missing.source, MetadataSource::Unavailable);
    let malformed = reader.read(&raw("allow id 3333:4444 unexpected"));
    assert_eq!(malformed.source, MetadataSource::Unavailable);
}

#[test]
fn empty_required_identity_is_not_a_match() {
    let tree = TempTree::new();
    write_receiver(&tree);
    fs::write(tree.root.join("1-2.4/idVendor"), "").expect("empty vendor");
    let metadata = SysfsMetadataReader::with_root(tree.root.clone())
        .read(&raw("allow id 3333:4444 via-port \"1-2.4\""));
    assert_eq!(metadata.source, MetadataSource::Unavailable);
    let _ = Path::new("");
}
