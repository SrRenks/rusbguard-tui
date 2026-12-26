//! Phase 1 defines the non-forgeable mutation tokens but deliberately does not
//! yet expose any backend mutation method. These types are consumed by the
//! guarded mutation phases; until then they are compiled and tested so their
//! privacy and move-only properties cannot regress.

use crate::domain::device::{AuthorizationTarget, DeviceRecord};
use crate::domain::identity::{
    ConnectionGeneration, DeviceFingerprint, DeviceId, SnapshotRevision,
};
use crate::domain::reject::RejectImpact;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceAction {
    Allow,
    Block,
    Reject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Persistence {
    Temporary,
    Permanent,
}

/// The exact facts the user confirmed.
///
/// Sensitivity to state change is structural: equality includes the
/// connection generation, device snapshot revision, device ID, fingerprint,
/// current target and reject impact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionBasis {
    connection_generation: ConnectionGeneration,
    snapshot_revision: SnapshotRevision,
    device_id: DeviceId,
    fingerprint: DeviceFingerprint,
    current_target: AuthorizationTarget,
    reject_impact: RejectImpact,
}

impl ActionBasis {
    #[allow(dead_code)]
    pub(crate) fn new(
        connection_generation: ConnectionGeneration,
        snapshot_revision: SnapshotRevision,
        device: &DeviceRecord,
        reject_impact: RejectImpact,
    ) -> Option<Self> {
        Some(Self {
            connection_generation,
            snapshot_revision,
            device_id: device.id,
            fingerprint: device.fingerprint.clone(),
            current_target: device.target?,
            reject_impact,
        })
    }

    fn same_facts(&self, other: &Self) -> bool {
        self == other
    }
}

/// A user-confirmed intent bound to an exact basis and snapshot revision.
///
/// The constructor is private to the action-guard boundary. The UI sends a
/// confirmation message; the engine/guard is the only code allowed to create
/// this value. It has no `Clone` implementation because a confirmation must
/// not be duplicated or replayed.
#[derive(Debug)]
#[allow(dead_code)]
pub struct ConfirmedIntent {
    basis: ActionBasis,
    action: DeviceAction,
    persistence: Persistence,
}

impl ConfirmedIntent {
    /// ```compile_fail
    /// use usbguard_tui_rs::domain::action_guard::ConfirmedIntent;
    /// let _ = ConfirmedIntent { basis: unreachable!(), action: unreachable!(), persistence: unreachable!() };
    /// ```
    #[allow(dead_code)]
    fn new(basis: ActionBasis, action: DeviceAction, persistence: Persistence) -> Self {
        Self {
            basis,
            action,
            persistence,
        }
    }

    /// Returns false once the underlying state changes or is unavailable.
    /// Callers pass `None` when the state is stale or disconnected.
    #[allow(dead_code)]
    pub fn is_valid_for(&self, current: Option<&ActionBasis>) -> bool {
        current.is_some_and(|basis| self.basis.same_facts(basis))
    }

    #[allow(dead_code)]
    pub fn action(&self) -> DeviceAction {
        self.action
    }

    #[allow(dead_code)]
    pub fn persistence(&self) -> Persistence {
        self.persistence
    }
}

/// A single-use, non-cloneable target for a verified device action.
///
/// The fields and constructor are private to the action-guard module. No
/// public API can call the constructor or build the struct literal. The
/// future backend mutation method must take this value by value and consume
/// it. In Phase 1 no such method exists.
///
/// The type is not `Clone`:
/// ```compile_fail
/// use usbguard_tui_rs::domain::action_guard::VerifiedDeviceTarget;
/// fn require_clone<T: Clone>() {}
/// require_clone::<VerifiedDeviceTarget>();
/// ```
///
/// The constructor is not public:
/// ```compile_fail
/// use usbguard_tui_rs::domain::action_guard::VerifiedDeviceTarget;
/// let _ = VerifiedDeviceTarget::new(unreachable!(), unreachable!(), unreachable!());
/// ```
#[derive(Debug)]
#[allow(dead_code)]
pub struct VerifiedDeviceTarget {
    device_id: DeviceId,
    connection_generation: ConnectionGeneration,
    snapshot_revision: SnapshotRevision,
}

impl VerifiedDeviceTarget {
    #[allow(dead_code)]
    fn new(
        device_id: DeviceId,
        connection_generation: ConnectionGeneration,
        snapshot_revision: SnapshotRevision,
    ) -> Self {
        Self {
            device_id,
            connection_generation,
            snapshot_revision,
        }
    }

    /// Consume the token and return the fields a future guarded backend
    /// adapter needs. The backend mutation operation must accept the token
    /// itself, not a raw device ID.
    #[allow(dead_code)]
    pub(crate) fn into_parts(self) -> (DeviceId, ConnectionGeneration, SnapshotRevision) {
        (
            self.device_id,
            self.connection_generation,
            self.snapshot_revision,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::identity::DeviceFingerprint;

    fn basis(revision: u64, target: AuthorizationTarget, impact: RejectImpact) -> ActionBasis {
        let device = DeviceRecord {
            id: DeviceId::new(5),
            raw_rule: "allow id 1:2 name \"x\"".to_owned(),
            target: Some(target),
            fingerprint: DeviceFingerprint {
                vid_pid: Some("1:2".to_owned()),
                ..DeviceFingerprint::default()
            },
            parse_error: None,
        };
        ActionBasis::new(
            ConnectionGeneration::new(1),
            SnapshotRevision::new(revision),
            &device,
            impact,
        )
        .expect("test device has a target")
    }

    #[test]
    fn confirmation_is_valid_only_for_identical_basis() {
        let impact = RejectImpact::Clear {
            checked_rule_ids: vec![],
        };
        let confirmed_basis = basis(7, AuthorizationTarget::Allow, impact.clone());
        let intent = ConfirmedIntent::new(
            confirmed_basis.clone(),
            DeviceAction::Allow,
            Persistence::Temporary,
        );
        assert!(intent.is_valid_for(Some(&confirmed_basis)));
        assert!(!intent.is_valid_for(None));
        assert!(!intent.is_valid_for(Some(&basis(8, AuthorizationTarget::Allow, impact.clone(),))));
        assert!(!intent.is_valid_for(Some(&basis(7, AuthorizationTarget::Block, impact.clone(),))));
        assert!(!intent.is_valid_for(Some(&basis(
            7,
            AuthorizationTarget::Allow,
            RejectImpact::Unknown {
                rule_ids: vec![],
                reason: "test".to_owned(),
            },
        ))));
    }

    #[test]
    fn verified_target_consumes_into_parts() {
        let target = VerifiedDeviceTarget::new(
            DeviceId::new(9),
            ConnectionGeneration::new(2),
            SnapshotRevision::new(3),
        );
        assert_eq!(
            target.into_parts(),
            (
                DeviceId::new(9),
                ConnectionGeneration::new(2),
                SnapshotRevision::new(3),
            )
        );
    }
}
