//! Pure domain types and read-only state.
//!
//! This layer has no zbus or terminal dependency. USBGuard remains the owner
//! of rule matching, policy evaluation and authorization decisions.

pub mod action_guard;
pub mod backend;
pub mod device;
pub mod error;
pub mod identity;
pub mod reject;
pub mod rule;
pub mod rule_syntax;
pub mod state;

pub use backend::{BackendEvent, DeviceQuery, RawDevice, RawRule, UsbGuardBackend};
pub use device::{AuthorizationTarget, DeviceRecord};
pub use error::BackendError;
pub use identity::{ConnectionGeneration, DeviceFingerprint, DeviceId, RuleId, SnapshotRevision};
pub use reject::{RejectAnalysis, RejectImpact};
pub use rule::{RulePersistence, RuleRecord};
pub use state::{ConnectionStatus, EventKind, EventRecord, ReadOnlyState};
