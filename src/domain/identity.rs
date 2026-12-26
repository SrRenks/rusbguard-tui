use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceId(u32);

impl DeviceId {
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleId(u32);

impl RuleId {
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for RuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConnectionGeneration(u64);

impl ConnectionGeneration {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SnapshotRevision(u64);

impl SnapshotRevision {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Fields used to revalidate a device across snapshots.
///
/// Missing fields are represented as `None`; they are never replaced with
/// placeholder values. The hash is a descriptor fingerprint, not evidence of
/// cryptographic authenticity.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeviceFingerprint {
    pub vid_pid: Option<String>,
    pub name: Option<String>,
    pub serial: Option<String>,
    pub hash: Option<String>,
    pub parent_hash: Option<String>,
    pub via_port: Option<String>,
    pub interfaces: Vec<String>,
    pub connect_type: Option<String>,
}

impl DeviceFingerprint {
    pub fn has_valid_hash(&self) -> bool {
        self.hash.as_deref().is_some_and(is_valid_device_hash)
    }
}

pub fn is_valid_device_hash(value: &str) -> bool {
    is_legacy_hex_hash(value) || is_base64_sha256_hash(value)
}

fn is_legacy_hex_hash(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn is_base64_sha256_hash(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 44 || bytes[43] != b'=' || !is_base64_char(bytes[42]) {
        return false;
    }
    // A 32-byte SHA-256 digest leaves four significant bits in this
    // character. Only characters with zero low padding bits are canonical.
    if !b"AEIMQUYcgkosw048".contains(&bytes[42]) {
        return false;
    }
    bytes[..42].iter().all(|byte| is_base64_char(*byte))
}

fn is_base64_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'+' || byte == b'/'
}
