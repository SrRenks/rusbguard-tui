//! Guarded action foundations for value-based USBGuard mutations.
//!
//! This module owns the mutation-offer lifecycle, confirmation expiry and the
//! single-use targets a future backend adapter will consume. It has no backend
//! handle and performs no D-Bus calls. The guard borrows the complete
//! [`ReadOnlyState`](crate::domain::ReadOnlyState) only to validate offers and
//! confirmations against its generation and snapshot revision.

mod device;
mod guard;
mod offer;
mod rule;

#[cfg(test)]
mod property_tests;
#[cfg(test)]
mod rule_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;

pub use device::{
    ActionBasis, ConfirmedIntent, DeviceAction, DeviceHandle, Persistence, PersistenceCapability,
    VerifiedDeviceTarget,
};
pub use guard::{ActionGuard, CONFIRMATION_TTL};
pub use offer::{ActionOffer, GuardError, MutationHold, MutationOutcome, OfferId, OfferKind};
pub use rule::{ConfirmedRuleRemoval, RuleHandle, RuleRemovalBasis, VerifiedRuleTarget};

pub(crate) use device::VerifiedDeviceTargetParts;
pub(crate) use rule::VerifiedRuleTargetParts;
